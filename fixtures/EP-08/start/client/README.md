# stock

Asks the stock server from a terminal.

```
stock --server 127.0.0.1:7070 put flour 12
stock --server 127.0.0.1:7070 take flour 2
stock --server 127.0.0.1:7070 get flour
stock --server 127.0.0.1:7070 list
```

It prints a line `sku quantity` with what there is now, or one for each thing. It ends with 0, with 1 if the server says no, and with 2 if the command is wrong or the server does not answer. Whatever is wrong is said on standard error, and then standard output is empty.
