# 0012. Scouts find places for the seed, and the kind of question picks the scout and its model

Date: 2026-11-29

## Context

The seed writes down the set of files a unit touches from the repository's
documents, and then reads that set itself. Where a repository has no
`AGENTS.md` and a thin `README`, the session finds the set by searching. In
a large tree that search opens many files that the report never names, and
they stay in the session for the rest of the seed.

`kt-codebase-analysis` sends exploration agents out, and the seed did not
use them. Its text said that a stage runs that skill only when the owner
asks. The skill fits the seed badly as it is. Its deepen step repeats the
seed's own reading. Its summary has five sections that the seed would read
and then check line by line. Its exploration agents report without
`path:line` and are asked why the code was written as it is, which the seed
forbids to invent.

An agent's answer differs in how the session can check it. A place is
checked by opening it. A path through the code is checked hop by hop. A
"no" over a set of sites is checked only by reading every site, which is
the work the agent was meant to save.

## Decision

The seed has three scouts, one subagent file each in
`skills/kt-start/subagents/`, and the step `scouts` of `kt-start` says when
one runs, how it is asked and what its answer is. A scout reads ahead and
reports places. The session still reads everything the report names, and a
scout's answer is a map, as the context step says of every summary.

The kind of question picks the scout, and the installer's profile of each
agent names its model, keyed by the subagent's name. The Claude Code profile
names these, and `--model <subagent>=<model>` sets another for one install:

- `kt-locator` answers where something is, with places, on the smallest
  model. A wrong place costs the session one read.
- `kt-tracer` answers how something works, with a path at `path:line` per
  hop, on a mid-size model. The session opens each hop.
- `kt-sweeper` answers whether something holds at every site of a set, with
  a verdict per site, on the session's own model, which Claude Code gives a
  subagent without a model line. The session cannot check a `no` without
  reading the site.

A question goes to a scout when the map and one search do not place a thing
the unit names, when the unit relies on an undescribed mechanism outside
the scoped set, or when the unit rests on what holds at every site of a set
of about twenty or more. Below that count the session reads the sites
itself, as the seed already asks for callers. Where the map places the unit,
no scout runs.

A `no` at every site of a sweep that the unit would build on stays `agent`
by provenance, and the challenge round puts it to the owner with the count
of sites and what the searches may miss.

The survey step of `kt-codebase-analysis`, which explores the codebase in
parallel, sends its subagent `kt-explorer` on the session's model. A stage
runs that skill only when the owner asks.

## Rejected alternatives

- The seed runs `kt-codebase-analysis` whole. Its deepen rounds and its
  summary repeat what the seed does under a stricter rule, and the session
  would pay for both.
- The seed runs only the exploration steps of that skill's script. An agent
  needs a shell to run them, and katai's scouts have no shell, because a
  shell can write.
  The steps ask for reasons and report no `path:line`.
- One scout, with the model chosen at each dispatch. The three kinds differ
  in what they report and in what they must not do, which is a stance. A
  model chosen per dispatch is also a judgment of how hard an area is,
  made before anyone has read it.
- The model chosen by how hard the area looks. The session knows the kind
  of its question before the scout runs. It does not know the difficulty.
- The smallest model sums up large amounts of content. A summary cannot be
  checked without reading what it sums up. A list of places can, so the
  smallest model locates.
- A scout that judges the design, on the strongest model. A choice about
  the unit goes to the owner in the challenge round, and the plan's attack
  tries its claims later.
- The sweeper pinned to the strongest model by name. The session may run on
  a stronger or a weaker one, and the sweeper stands in for the session's
  own reading.
- A fixed task per scout, as the cold read and the audit have. Their
  fixed arguments keep the author's hints out of a check. A scout's question is
  free text, and the step `scouts` says what the prompt leaves out.
- A threshold by the size of the repository. A large tree with a map needs
  no scout, and a small one whose code uses other words than the owner may
  need one.
- Scouts for the candidates of `kt-start-next`. The owner picks one
  candidate, and the reading for the others would be thrown away.

## Consequences

A seed in a repository without a map starts agents, which cost tokens in a
burst. Record 0009 has the plan stage land the orientation that the root
file lacks, so a later unit finds a map and asks fewer "where" questions.

Two mechanisms explore a tree: the scouts, and the subagent `kt-explorer`
of `kt-codebase-analysis`, which runs that skill's script and needs a shell.
They share nothing.

The count of twenty, the three forms and the three subagent files rest on
no unit built with them. The first seeds in a repository without a map show
whether a locator on the smallest model names the right places, and the
examples in the subagent files are the place to correct that.
