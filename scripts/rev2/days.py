"""The days of every zone that the computer knows, against the clock of Python."""
import datetime
import subprocess
import sys
import zoneinfo

UTC = datetime.timezone.utc
QUARTER = 900


def begins(zone, year):
    """When each day of a year begins: the first moment, a quarter of an hour after another, that is of that day or later."""
    clock = zoneinfo.ZoneInfo(zone)
    at = int(datetime.datetime(year, 1, 1, tzinfo=UTC).timestamp()) - 2 * 86400
    end = int(datetime.datetime(year + 1, 1, 1, tzinfo=UTC).timestamp()) + 3 * 86400
    first = {}
    # From one hour to the next one the day changes once at most: only there it looks at each quarter.
    last = datetime.datetime.fromtimestamp(at, clock)
    latest = last.date()
    while at < end:
        now = datetime.datetime.fromtimestamp(at + 3600, clock)
        if now.date() != last.date() or now.utcoffset() != last.utcoffset():
            for quarter in range(at, at + 3600 + 1, QUARTER):
                day = datetime.datetime.fromtimestamp(quarter, clock).date()
                while latest < day:
                    latest += datetime.timedelta(days=1)
                    first[latest] = quarter * 1000
        at, last = at + 3600, now
    return first


def main():
    everything = [(2026, sorted(zoneinfo.available_timezones()))]
    odd = ['Pacific/Apia', 'America/Havana', 'Asia/Beirut', 'Africa/Cairo', 'America/Asuncion', 'America/Santiago', 'Asia/Tehran', 'Atlantic/Azores',
           'America/Scoresbysund', 'America/Nuuk', 'Asia/Gaza', 'Antarctica/Troll', 'Australia/Lord_Howe', 'Europe/Madrid', 'America/New_York', 'America/St_Johns']
    everything += [(year, odd) for year in (1994, 2001, 2006, 2011, 2016, 2018, 2024, 2025, 2030)]
    days = bad = 0
    nobody, shown = set(), 0
    for year, zones in everything:
        out = subprocess.run(['rev2', 'days', str(year), *zones], capture_output=True, text=True, check=True).stdout
        known = {}
        for line in out.splitlines():
            zone, date, *more = line.split('\t')
            if date == 'nobody':
                nobody.add(zone)
                continue
            if zone not in known:
                known[zone] = begins(zone, year)
            day = datetime.date.fromisoformat(date)
            since, until = known[zone][day], known[zone][day + datetime.timedelta(days=1)]
            days += 1
            if [int(more[0]), int(more[1])] != [since, until] or since < until and (more[2] != date or more[3] != date):
                bad += 1
                if shown < 25:
                    shown += 1
                    print('  different:', zone, date, 'expected', since, until, 'got', *more)
    print(f'{days} days of {len(everything[0][1])} zones: {bad} are not as Python says; zones that nobody knows: {sorted(nobody)}')


main()
