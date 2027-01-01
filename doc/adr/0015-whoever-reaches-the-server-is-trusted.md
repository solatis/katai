# 0015. Whoever reaches the server is trusted in this iteration

Date: 2026-12-08

## Context

The server holds the plans and the code of the owner's units, and an answer
on its pages approves a plan or a pull request
([0008](0008-a-document-is-markdown-with-marked-parts.md)). Where it
listens is the owner's setting
([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).

The owner decided: "right now no authentication, trust is assumed if
someone has access -- proper trust is for later, and I'm thinking of
jupyter-notebook-style 'enter token'-style trust" (owner, 2026-12-08). The
first draft of this record put a token on the routes that only the command
`katai` uses. The owner rejected it: "i explicitly asked for 'no
authentication', please follow my directions" (owner, 2026-12-08).

## Decision

This iteration has no authentication (owner, 2026-12-08). Whoever can
reach the server at an address that it knows reads every unit, can reply
as the owner, and can call every route, also the ones that the command
`katai` uses.

- **The server allows only the hosts that it is set up with**
  (owner, 2026-12-08). Without that check two attacks reach it. In a
  cross-site request forgery (CSRF), a page of another site, open in a
  browser on the server's machine, posts a reply to the loopback address,
  and a reply becomes the next prompt of a session that runs commands. In
  DNS rebinding, a site points a name of its own at the server's address,
  and its page then reads the server as its own origin. Asked about it, the owner answered that the server
  "would expect only from the active hostname", and that "it's not a bad
  idea to enable configuring the hostname it should listen to, maybe
  allow multiple". The check needs no secret and no login, and it does
  not ask who sends a request.
  - katai allows only its own hosts, like virtual hosts. An allowed host
    is a host and a port. Each of katai's names counts on the port
    that it bound: `localhost`, `127.0.0.1`, `[::1]`, each name of the
    setting `hosts`, and the address of the setting `bind`, also where it
    binds every address, such as `0.0.0.0`. The host and port of the
    setting `public_url` are an address too, and its port is the default
    of its scheme where it names none (owner, 2026-12-15)
    ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
  - A request whose `Host`, host and port together, is none of these
    addresses is refused, with one line that names the settings
    `server.hosts` and `server.public_url`. The line is what the owner
    reads, so the tests hold it to one line that names both settings.
  - An unsafe method is any method but GET, HEAD and OPTIONS. Where a
    browser's request with an unsafe method carries an `Origin`, the
    `Origin` must be one of the same addresses, or the server
    refuses it. A request without an `Origin` passes, and a command sends
    none (owner, 2026-12-15).
  - So the `Origin` check stops CSRF, and the `Host` check stops DNS
    rebinding, because the rebound name is no allowed host.
- Without settings the server listens on the loopback address, so "whoever
  can reach it" is then what runs on the owner's own machine.
- An owner who binds another address, or puts something in front of the
  server, decides who reaches it.
- A reply does not prove that the owner sent it. A session runs as the owner's
  account and can run every command of katai. katai keeps a session from approving by
  mistake, because an approval is a decision that the form of a reply sends.
  It does not keep a session from doing so on purpose.

What a later token needs from the design, as a notebook server asks for
one, and no more than this:

- Every page and every request of a page passes one place in the server
  where a check can stand. The routes of the pages and the routes of the
  command are two groups from the first version, so that each can get a
  check of its own.
- A link that katai prints is built in one place from the settings, so that
  a token can be added to it.
- No page puts a secret into an address today, so nothing has to move.

## Rejected alternatives

- A login of katai's own in this iteration. Rejected by the owner.
- A token on the routes of the command, which a page never needs. Rejected
  by the owner: it is authentication, and this iteration has none.
- No check of a request at all, which this record held until a review of
  the design. Rejected by the owner with their answer above: the setup
  without settings trusted every page that the owner opened in a browser
  while the server ran.
- A check only of whether a browser says that a request comes from
  another site. It needs no setting. Rejected by the owner, who picked
  the check of names as well: a site that points a name of its own at the
  server's address sends requests that the browser counts as the site's
  own.
- A check that tells a local request from a remote one by its address or by
  the headers of a proxy, as the outside tool that katai leaves does.
  Rejected: a proxy in front of that tool has to forge those headers to
  pass.
- A signature on a reply, so that a session cannot forge an approval.
  Rejected: the session runs as the owner's account and could read any
  key.
- A check of the host alone, without its port. Rejected by the owner
  (2026-12-15): a page of another program on a loopback name and another
  port would pass.
- A check of `Origin` against the request's own `Host`. Rejected by the
  owner (2026-12-15): one set of addresses serves both checks.
- 421 Misdirected Request for a refused request. Rejected by the owner
  (2026-12-15): no client of katai retries on another connection, and
  browsers show it as an error of the connection.

## Consequences

- **Whoever reaches the server at a known address can run commands as the
  owner's account.** That is
  more than a forged answer. A reply starts a turn of a session and is read
  there
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)), and that
  session runs shell commands in the owner's worktree. The
  owner accepted that: "if someone can access our server, they can
  already access our coding agents anyway. We'll implement proper auth
  protection later" (owner, 2026-12-08). No request names a program that
  the server runs: the server runs the `codex` of its own `PATH`
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- An owner who binds the server to a network, or puts a proxy without a login
  in front of it, gives that to everyone on that network. The overview
  says so.
- Another user of the same machine can reach a loopback port, and so has
  it too.
- A setup that reaches the server at an address that is none of katai's
  addresses gets a refusal that names the settings `server.hosts` and
  `server.public_url`. The owner adds the name in the file or on the page
  of the settings
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
- A name of `hosts` serves on the port that katai bound. A proxy in front
  of katai can run on another port or under another host name. Where it
  passes the browser's `Host` on, it works only through `public_url`,
  whose host and port are the address that the browser opens. Where it
  replaces the `Host`, the `Host` that it sends has to name one of katai's
  addresses, such as the loopback name with katai's port. A `Host` without
  a port names its host on port 80 and on port 443, because the server
  cannot tell which scheme a proxy in front of it serves. Behind either
  proxy, a request with an unsafe method from katai's page passes where the
  page's `Origin` is the address of `public_url`, or where the proxy
  drops the `Origin`.
- A page of katai that sets the referrer policy `no-referrer` would make
  the browser send `Origin: null` with its own requests with unsafe methods,
  which the server refuses. katai serves no page yet. That was read in
  the Fetch standard and not run.
- The check of `Origin` rests on browsers that send it with every request
  that changes something from another site. That was read and not run.
  The browser test of CI runs one such request
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- Proper trust is the first thing to design when a second person uses
  katai.
