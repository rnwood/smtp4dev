# Database upgrade fixture

`smtp4dev-3.20.1-upgrade.db` was created in an isolated data directory with the official upstream Windows x64 3.20.1 release (`Rnwood.Smtp4dev-win-x64-3.20.1.zip`, SHA-256 `d3c5d07ff022849e9d3595227a8d73f5361a5ae69d22f3675f0bffc7718d8bcd`) and seeded only with synthetic `example.test` messages and sessions.

It contains 22 EF migrations, 2 messages and 3 sessions. The upgrade test copies this fixture before opening it, so it remains immutable and contains no personal mailbox data.
