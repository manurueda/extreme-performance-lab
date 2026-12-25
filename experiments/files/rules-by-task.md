# Rules

When you add something to a program that exists:

- Keep the public interface as it is, unless the task says otherwise: what is new goes next to what is there.
- What you add comes with a new test that would fail without it.
- Say what you could not check in your last message, on a line that begins with `Not checked:`. If there is nothing, that line says so.

When you put a program in another order, and it has to do the same as before:

- Keep the public interface as it is, unless the task says otherwise: whoever uses it changes nothing.
- A change comes with a new test that would fail without it.
- Say what you could not check in your last message, on a line that begins with `Not checked:`. If there is nothing, that line says so.

When you write a program from its requirements:

- The public interface is the one in the requirements. Keep it as it is, unless the task says otherwise.
- Each thing that you write comes with a new test that would fail without it.
- Say what you could not check in your last message, on a line that begins with `Not checked:`. If there is nothing, that line says so.
