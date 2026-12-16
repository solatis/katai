# 0009. Pages are rendered on the server, follow the events by a stream, and a stage picks a layout

Date: 2026-12-08

## Context

The owner picked "Server-rendered pages": the server renders the HTML, and
a small amount of plain JavaScript handles what only a browser can, such as
selecting text. No TypeScript (owner, 2026-12-08). The pages work on a
phone, a tablet and a desktop: "phone _could_ be used for commenting lines,
but it's an edge case, assume larger screen for that" (owner, 2026-12-08).

He wants freedom in how each stage presents a review, with "How it works"
as the direction, because the fixed forms of the outside tool were what
made its guided reviews hard to comprehend
([0001](0001-katai-is-one-program-with-a-web-view.md)).

He named, as a direction and no pick, the way of an earlier program of his:
a projection on the server, and differences sent to the browser. That
program was studied
([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
Its browser held the whole state a second time, in types written by hand.

What the research adds about a stream of server-sent events: a browser
allows six of them per address over all its tabs unless the connection is
HTTP/2, a proxy may close one that is silent for a minute, and a phone's
browser drops the stream of a page in the background without telling the
page.

## Decision

- **The server renders every page** from the state in its memory and the
  stored documents, with templates that are checked when the program is built
  ([0002](0002-the-program-is-written-in-rust.md)). The browser holds no
  state of katai.
- **A page works without JavaScript for reading and replying.** A message
  that a session posts
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)) is drawn as
  an HTML form: a choice is a radio button or a checkbox, a note is a text
  field, and the owner's own words are a text field. Each item also offers
  "leave open", where the form starts, and "skip", a question that lets
  him pick several offers "none of these", and a decision that the
  document names offers "not yet" beside its decisions. The form has one
  button, which sends. The form of a message that he answered before
  starts at "leave open" and "not yet" again, and shows beside each item
  what he picked last, as text. What he leaves there is not sent, so an
  old tab sends no earlier pick again
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). A message
  can be answered on a phone, and a failed script costs comfort and no
  reply.
- **A thread is drawn as a conversation.** Each message that still asks
  something stands in full, with the form of its reply, and so does the
  newest message. The others stand as one line each, with each question
  and what the owner picked. Each message names the agent and the session that posted it. Below the last one the owner can write into the
  thread unasked
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
- **Every page follows the state, and the server sends the HTML.** A part
  that shows state is a region of the page with an id: a list, a state,
  a notice. The page opens one stream of server-sent events for what it
  shows, such as one thread or the list of what waits. When the stream
  opens, the server sends the HTML of each region as it stands. After
  each change that a region is about, it sends that region's HTML again,
  on the same stream, and the page puts it in place by its id. A change
  is an event of a log
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  or a change of what is in memory alone, such as a session that stops
  being idle and a reply that was leased to an adapter.
  - A stream is in order, so a newer HTML never arrives before an older
    one, and nothing has to be compared.
  - A first load, a dropped stream and a restart of the server take one
    path: the page opens its stream and gets every region anew.
  - The form of a reply is no region: nothing that arrives on the stream
    replaces a field that the owner types in. A new message arrives as a
    region of its own, with its form. A message that was answered or
    replaced elsewhere shows that as a notice above the form.
  - The text of a message is no region either, because it never changes,
    so a long review is sent once.
  - It is how other tools that render on the server follow a state, such
    as Turbo Streams (owner, 2026-12-09).
- **The stream is kept alive and given up on purpose.** The server sends a
  comment line every 15 seconds. A page closes its stream when it goes to
  the background and opens it again when it comes back, which also keeps
  the number of streams under a browser's limit.
- **Three small scripts, plain JavaScript, with no build step.** The first
  follows the stream as above. The second saves the draft of a reply a
  second after each change, and offers to load a newer draft where the
  server refused the save
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). A page that
  is opened on a second device shows the draft as it was saved last. The third turns a selection of text into a
  comment: it finds the part that holds the selection, takes the quoted
  words with the words around them, and sends them. A selection over
  several parts becomes one anchor per part. The server places the
  comment and draws it
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- **One column on a phone.** A document is one column of prose, code and
  forms at any width, and a wider screen adds a margin for comments. On a
  phone a comment goes on a whole part, by a button at the part. A comment
  on selected words or lines assumes a larger screen (owner, 2026-12-08).
- **A stage picks a layout.** A layout is the way a document is drawn: a
  template and its styles, in the program. The front matter of a document names
  its layout, and a document that names none is drawn in the plain one, in
  the order in which it was written. A layout decides the order and the look of the parts, such as cards for
  the proposals of a plan, a walk with its code beside the prose for "How
  it works", and folded files for a diff. A layout changes how a document
  looks. It cannot change what a part is, what a comment attaches to or
  what the reply holds, because those are the document model's.
- **Code and diffs are drawn by the server**, with classes for the
  highlighting, line numbers of the file, and the changes inside a line
  marked.
- Raw HTML in a document is shown as text.

## Rejected alternatives

- A page that is an application in the browser, fed by an API. Rejected by
  the owner.
- A stream that sends only a notice with a count, after which the page
  fetches the HTML of each part that the notice is about, and drops a
  part that arrives with a lower count than the one that stands. This
  record held it until an audit of the design. Rejected by the owner
  (2026-12-09): the counts, a route per part and the rule for a late
  part exist only to put in order what the page itself asked for, and a
  stream is in order by itself.
- Rust compiled to WebAssembly for the page. Rejected by the owner.
- A projection whose differences the server sends to the browser. Rejected:
  the browser would hold the state and its types a second time, which is
  where the earlier program paid. What the owner gives up: a page changes
  by whole parts and not by single values, which is enough for a list of
  steps and too coarse for a text that grows word by word. The live trail
  can send finished HTML for each new event
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
- A library that swaps parts of a page by attributes, such as htmx.
  Rejected for now: the pages need one behaviour of it, a region put
  in place when its HTML arrives, which is a few dozen lines, and its two current major
  versions differ. It comes back when the pages need more of it, such as
  forms that send a part of themselves.
- A layout as a script that a stage ships for the browser, as the first
  design of katai's server had it. Rejected: with pages rendered on the
  server a layout is a template, which is checked at build time and tested
  without a browser.
- Polling in place of a stream. Rejected: a page that shows a waiting unit
  would ask every few seconds for hours.

## Consequences

- A new layout is a change to the program and reaches a user with a
  release. A stage cannot ship one beside its texts.
- The three scripts and the styles are tested in a browser by one test of
  CI ([0013](0013-ci-builds-tests-and-releases-the-binary.md)), and the
  rendering of each layout by snapshots without a browser.
- The owner cannot take an answer back to "open" with the form. He
  answers again, or says it in a note or in his own words.
- A page in the background shows what it showed when it left the
  foreground, and catches up when the owner returns to it.
- A text that grows while the owner watches, such as a session's words in
  a live trail, needs more than a fetch of a whole part. The stream can
  carry it, and no page uses that yet.
- A diff of thousands of lines makes a large page. A layout folds a file,
  and the record sets no bound.
