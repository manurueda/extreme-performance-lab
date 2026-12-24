//! What waits for whoever takes it, with a limit of bytes and not only of messages.
//!
//! A message can have 16 MiB, so a limit of a thousand of them is none: a client that stops reading would take all the
//! memory of the machine. Here each message takes as much room as it has bytes, and gives it back when somebody takes it
//! out.

use std::sync::{Arc, Weak};
use std::task::{Context, Poll};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

/// How many bytes can wait in one queue. A message that is larger than this waits alone.
pub const ROOM: usize = 64 * 1024 * 1024;

/// Something that takes room.
pub trait Weight {
    /// How many bytes, more or less.
    fn weight(&self) -> usize;
}

impl Weight for Vec<u8> {
    fn weight(&self) -> usize {
        self.len()
    }
}

/// It could not get in: there is no room, or nobody is there any more to take it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused;

/// A message, and the room that it takes until this goes.
type Held<T> = (T, OwnedSemaphorePermit);

/// The way in. When the last one goes, whoever takes out hears that there is no more.
#[derive(Debug)]
pub struct Sender<T> {
    messages: mpsc::Sender<Held<T>>,
    room: Arc<Semaphore>,
    /// All the room that there is.
    whole: u32,
}

/// The way in for somebody who does not keep it open.
#[derive(Debug)]
pub struct WeakSender<T> {
    messages: mpsc::WeakSender<Held<T>>,
    room: Weak<Semaphore>,
    whole: u32,
}

/// The way out.
#[derive(Debug)]
pub struct Receiver<T>(mpsc::Receiver<Held<T>>);

/// A queue for so many messages, that together have [`ROOM`] at most.
pub fn channel<T: Weight>(most: usize) -> (Sender<T>, Receiver<T>) {
    with_room(most, ROOM)
}

/// A queue with another limit of bytes.
pub(crate) fn with_room<T: Weight>(most: usize, room: usize) -> (Sender<T>, Receiver<T>) {
    let (messages, out) = mpsc::channel(most);
    let whole = u32::try_from(room).unwrap_or(u32::MAX);
    (Sender { messages, room: Arc::new(Semaphore::new(whole as usize)), whole }, Receiver(out))
}

// By hand, because what is in the queue does not have to be `Clone`.
impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self { messages: self.messages.clone(), room: self.room.clone(), whole: self.whole }
    }
}

impl<T: Weight> Sender<T> {
    /// What a message takes. Not even an empty one is free, and the largest one takes all that there is.
    fn price(&self, message: &T) -> u32 {
        u32::try_from(message.weight()).unwrap_or(u32::MAX).clamp(1, self.whole)
    }

    /// Puts one in, when there is room for it.
    pub async fn send(&self, message: T) -> Result<(), Refused> {
        let room = self.room.clone().acquire_many_owned(self.price(&message)).await.map_err(|_| Refused)?;
        self.messages.send((message, room)).await.map_err(|_| Refused)
    }

    /// Puts one in if there is room for it now.
    pub fn try_send(&self, message: T) -> Result<(), Refused> {
        let room = self.room.clone().try_acquire_many_owned(self.price(&message)).map_err(|_| Refused)?;
        self.messages.try_send((message, room)).map_err(|_| Refused)
    }
}

impl<T> Sender<T> {
    /// Comes back when nobody is there any more to take anything out.
    pub async fn closed(&self) {
        self.messages.closed().await;
    }

    /// Whether nobody is there any more.
    pub fn is_closed(&self) -> bool {
        self.messages.is_closed()
    }

    /// One that does not keep it open.
    pub fn downgrade(&self) -> WeakSender<T> {
        WeakSender { messages: self.messages.downgrade(), room: Arc::downgrade(&self.room), whole: self.whole }
    }
}

impl<T> WeakSender<T> {
    /// The way in, if somebody has kept it open.
    pub fn upgrade(&self) -> Option<Sender<T>> {
        Some(Sender { messages: self.messages.upgrade()?, room: self.room.upgrade()?, whole: self.whole })
    }
}

impl<T> Receiver<T> {
    /// The next one, when there is one. Nothing if there will be no more.
    pub async fn recv(&mut self) -> Option<T> {
        self.0.recv().await.map(|(message, _)| message)
    }

    /// The same, for whoever waits for several queues at once.
    pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<T>> {
        self.0.poll_recv(cx).map(|next| next.map(|(message, _)| message))
    }

    /// Whether there is none now.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bytes_have_a_limit_and_so_do_messages() {
        let (tell, mut heard) = with_room::<Vec<u8>>(3, 100);
        tell.try_send(vec![1; 60]).unwrap();
        assert_eq!(tell.try_send(vec![2; 41]), Err(Refused));
        tell.try_send(vec![2; 40]).unwrap();
        assert_eq!(tell.try_send(Vec::new()), Err(Refused), "not even nothing is free");
        // What goes out leaves its room, and no more than that.
        assert_eq!(heard.recv().await.unwrap().len(), 60);
        assert_eq!(tell.try_send(vec![3; 61]), Err(Refused));
        tell.try_send(Vec::new()).unwrap();
        tell.try_send(Vec::new()).unwrap();
        assert_eq!(tell.try_send(Vec::new()), Err(Refused), "three are waiting");
        assert_eq!(heard.recv().await.unwrap().len(), 40);
        tell.try_send(vec![4; 97]).unwrap();
    }

    #[tokio::test]
    async fn one_that_is_larger_than_everything_goes_alone() {
        let (tell, mut heard) = with_room::<Vec<u8>>(8, 100);
        tell.try_send(vec![1; 5000]).unwrap();
        assert_eq!(tell.try_send(vec![2]), Err(Refused));
        assert_eq!(heard.recv().await.unwrap().len(), 5000);
        tell.try_send(vec![2]).unwrap();
        // It waits until it can be alone.
        let large = tokio::spawn({
            let tell = tell.clone();
            async move { tell.send(vec![3; 5000]).await }
        });
        assert_eq!(heard.recv().await.unwrap(), [2]);
        assert_eq!(heard.recv().await.unwrap().len(), 5000);
        assert_eq!(large.await.unwrap(), Ok(()));
    }

    #[tokio::test]
    async fn whoever_waits_for_room_hears_that_nobody_is_there() {
        let (tell, heard) = with_room::<Vec<u8>>(8, 100);
        tell.try_send(vec![1; 100]).unwrap();
        let waits = tokio::spawn({
            let tell = tell.clone();
            async move { tell.send(vec![2; 100]).await }
        });
        tokio::task::yield_now().await;
        assert!(!waits.is_finished() && !tell.is_closed());
        drop(heard);
        assert_eq!(waits.await.unwrap(), Err(Refused));
        tell.closed().await;
        assert_eq!(tell.try_send(vec![3]), Err(Refused));
    }

    #[tokio::test]
    async fn whoever_holds_it_weakly_does_not_keep_it_open() {
        let (tell, mut heard) = channel::<Vec<u8>>(8);
        let weak = tell.downgrade();
        weak.upgrade().unwrap().send(vec![1]).await.unwrap();
        drop(tell);
        assert!(weak.upgrade().is_none());
        assert_eq!(heard.recv().await, Some(vec![1]));
        assert!(heard.is_empty());
        assert_eq!(heard.recv().await, None);
    }
}
