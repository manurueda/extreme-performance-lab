# What `shed` has to do

It keeps items (tools), members (neighbours), loans, and who is waiting for what. There is a command line and an HTTP server, and both do the same to the same data.

Whatever depends on the day is told the day. The program never looks at the clock.

## Words

**Errors** have a code: `invalid` (what was asked makes no sense by itself), `unknown` (an item, a member or an address that is not there), `exists`, `conflict`, `limit`, `overdue`, or `damaged`. If more than one thing is wrong, any of them is a good answer. Something that ends in an error changes nothing.

**An item**, as JSON: `{"id":"drill-1","name":"Drill","category":"power","state":"lent","member":"ana","until":"2026-03-16","waiting":0}`

- `category` is `null` if it has none.
- `state` is `free`, `lent`, or `held`: it is back, and kept for somebody who was waiting.
- `member` is who has it or for whom it is kept, and `until` the last day of that. Both are `null` if it is free.
- `waiting` is how many members are waiting for it. If it is held, the one that it is held for is counted too.

**A member**: `{"id":"ana","name":"Ana Ruiz","loans":1}`, where `loans` are the ones that have not been returned.

**A loan**: `{"item":"drill-1","member":"ana","from":"2026-03-02","due":"2026-03-16","renewed":0,"returned":null,"late":null}`

- `due` is the last day on which it is not late.
- When it is returned, `returned` is the day, and `late` is how many days after `due` that was, or 0.

The order of the fields does not matter. There are no others.

## The command line

The form is always `shed --data FOLDER COMMAND`, and the options of a command can be in any order after its name.

- **R01.** The answer goes to standard output: a JSON object in one line, or one line for each object if it is a list (nothing for an empty one). It ends with 0. An error goes to standard error in one line, `CODE: ` and an explanation, with nothing on standard output. It ends with 2 if the code is `invalid`, with 3 if it is `damaged`, and with 1 for the others.
- **R02.** A command that does not exist, an option that is missing, unknown, repeated or without its value, and one word too many are `invalid`.
- **R03.** Ids have from 1 to 32 characters, which are `a` to `z`, `0` to `9` and `-`. Names and categories have from 1 to 200 characters of any language, without control characters. Anything else is `invalid`. What goes in comes out exactly the same.
- **R04.** Dates are `YYYY-MM-DD`, from 0001-01-01 to 9999-12-31, and exist in the calendar of today. Anything else is `invalid`.

## Items and members

- **R05.** `item add ID --name NAME [--category CATEGORY]` answers the item. If there is one with that id, `exists`.
- **R06.** `item list --on DATE [--category CATEGORY] [--state STATE]` answers the items as they are on that day, by id. `item show ID --on DATE` answers one.
- **R07.** `member add ID --name NAME` answers the member, or `exists`. `member list` answers all of them, by id.
- **R08.** `item remove ID --on DATE` answers nothing. It is a `conflict` if it is not free. What happened with it can still be asked for (R17), and the id can be used again.

## Loans

- **R09.** `lend ITEM MEMBER --on DATE [--days N]` answers the loan, which is due N days later. N is from 1 to 60, and 14 if nobody says it. If the item is lent, `conflict`.
- **R10.** Nobody has more than 3 loans at once: `limit`.
- **R11.** Who has something that is late on that day cannot take anything else: `overdue`. Waiting for something is not taking it.
- **R12.** `return ITEM --on DATE` answers the loan. If the item is not lent, `conflict`.
- **R13.** `renew ITEM --on DATE` answers the loan, which is now due as many days after that date as it was lent for in the beginning. It is `overdue` if it is late, a `conflict` if somebody is waiting for it or it is not lent, and `limit` if it was renewed twice already.
- **R14.** `wait ITEM MEMBER --on DATE` puts a member at the end of the line for an item, and answers `{"item":"drill-1","member":"ana","position":1}`. If the item is free or that member has it, `conflict`. If that member is already waiting for it, `exists`.
- **R15.** If somebody is waiting when an item is returned, it is held for the first one, on that day and the 3 days after. Only that member can take it, and then leaves the line. For anybody else it is a `conflict`.
- **R16.** If that member does not come, they are out of the line, and from the next day on it is held for the next one, again for that day and the 3 days after, and so on. When nobody is left it is free. Nobody has to run anything for that to happen.
- **R17.** `history ITEM` answers all the loans of an item, the oldest one first.
- **R18.** `overdue --on DATE` answers the loans that are late on that day and have not been returned, as `{"item":"drill-1","member":"ana","due":"2026-03-16","late":2}`. The latest go first, and those with the same days by item.
- **R19.** The days of an item go forward: to lend, return, renew, wait for or remove it on a day before the last thing that was done with it is `invalid`.

## The data

- **R20.** If the folder is not there, it is made. What has been answered is there for whoever comes next, even if the program is killed right after answering.
- **R21.** If a file of the data was cut short or has something else in it, every command that needs it ends with `damaged`, and no file in the folder is changed, not even one that is only there for a lock. `serve` starts all the same, and each request that needs the data gets `damaged`.
- **R22.** Any number of programs can work with the same folder at once. Each command is done as if it were alone: of twenty that lend the same item, one does it.

## The server

- **R23.** `serve --port PORT` listens on 127.0.0.1 and nowhere else. With 0 the system chooses the port. When it is ready it prints `listening on http://127.0.0.1:PORT` in a line, with the real port, and nothing else on standard output. It goes on until somebody ends it.
- **R24.** These do the same as the commands, with the same rules. The answers are JSON, with `Content-Type: application/json`, and lists are arrays.

  | Request | Body | Answer |
  |---|---|---|
  | `GET /items?on=DATE`, also with `category` and `state` | | 200 |
  | `POST /items` | `id`, `name`, and perhaps `category` | 201 |
  | `GET /items/ID?on=DATE` | | 200 |
  | `DELETE /items/ID?on=DATE` | | 204, without a body |
  | `GET /items/ID/history` | | 200 |
  | `POST /items/ID/lend` | `member`, `on`, and perhaps `days` | 201 |
  | `POST /items/ID/wait` | `member`, `on` | 201 |
  | `POST /items/ID/return`, `POST /items/ID/renew` | `on` | 200 |
  | `GET /members` | | 200 |
  | `POST /members` | `id`, `name` | 201 |
  | `GET /overdue?on=DATE` | | 200 |

- **R25.** An error is `{"error":"CODE","message":"an explanation"}` with 400 for `invalid`, 404 for `unknown`, 500 for `damaged` and 409 for the others. A method that an address does not have gets 405 with `invalid`, and those that it has in `Allow`.
- **R26.** A body that is not a JSON object, a field that is missing, unknown or of another type, and a parameter that is missing, unknown or repeated are `invalid`. `null` is the same as leaving out a field that may be left out. All of JSON is understood, such as `\u00f1` and pairs of surrogates (half a pair is `invalid`), and in an address `%C3%B1` and, after the `?`, `+` as a space.
- **R27.** Several requests can come through one connection, one after another, each one in as many pieces as the network likes. With `Connection: close` the server closes it after answering.
- **R28.** A body of more than 64 KiB gets 413 and is not waited for. Nothing that a client sends ends the server or stops it from answering others, nor does a client that begins a request and does not go on.
- **R29.** While the server runs, the command line works with the same folder, and each one sees what the other does at once.
