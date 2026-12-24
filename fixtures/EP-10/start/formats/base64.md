# base64 | Values in base64

The first line has the names, and each of the others is a row. Each value is the base64 of its UTF-8 text, with `+`, `/` and `=` at the end, and between two values there is a `.`.

Reading takes values without the `=`. If there are some, they are as many as they should be. Other characters, a length that cannot be, bits left over that are not 0, and bytes that are not UTF-8 are refused.

```
bmFtZQ==.cXR5.bm90ZQ==
cGVhcg==.Mw==.cmlwZSwgc29mdA==
Zmln..c2F5ICJoaSI=
```
