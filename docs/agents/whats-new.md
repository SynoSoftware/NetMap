# Writing What's new

[docs/WHATS-NEW.md](../WHATS-NEW.md) tells a person why to install a release.
It holds only the version that comes next, under a heading such as
`## NetMap 0.1.1`. Each release overwrites the text of the one before, which
stays in Git and on its GitHub release. Write it from the person's side, in the
Fluent 2 tone: plain, short and task-first.

1. **Read first.** Read the text that you replace for its form, and every commit
   since the last release's tag. The first release has no tag before
   it, so its entry says what the program does.
2. **Open with the reason to install,** in one sentence that names the two or
   three biggest gains. Setup shows the entry only on an update, so the
   reader already has the program: say what they notice after this update. What
   only new people gain, such as another Windows version, comes just before the
   fixes.
3. **Start each point with what the person gains,** in bold. Then say what to
   select or press. Leave out how it works inside.
4. **Put the most important first,** both the sections and the points in them.
   Importance is how many people gain, and how much. Fixes come last.
5. **Claim only what is new.** Compare with the code of the last release, not
   only with the commit message. When a part of it already existed, claim only
   the rest.
6. **Cut what changes nothing for the reader:** internal work, sentences that
   repeat an earlier release, and how to upgrade. Keep a change that breaks a
   habit.
7. **Give a number only when it was measured,** and use the names the menu
   shows.

The text does not repeat the product's name. It uses headings, bold text, code
and one level of bullets only.
