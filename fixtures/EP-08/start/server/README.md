# stockd

Keeps how much there is of everything, and answers in the words of `stock-protocol`.

`stockd --port PORT --file FILE` listens on this computer. Port 0 is any that is free, and the first line that it prints says which one it is. `FILE` is made if it is not there. It is written whole after each change and before the answer:

```
stock 1
flour 12
salt 3
```

If it cannot read the file, it says so and ends with 2, without touching it.
