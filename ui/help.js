// Help in the editor (0.10): topics with steps, a search, "Show me" that waits until you did it,
// help with what is selected, a check of your own video when something is wrong, and a short tour.
//
// Parts that can be left out: set them to false. The rest keeps working.
const HP = {
  coach: true,   // Show me: points at the real button, step by step
  marks: true,   // help with what is selected, and the ? next to the blocks on the right
  fix: true,     // Something is wrong
  keys: true,    // All keys
  tour: true,    // the card for who opens the editor for the first time, and the tour (needs coach)
};
// A new topic: add one entry to HP_TOPICS and its Dutch to nl.json. That is all.
//   id, in   its name, and its group (HP_GROUPS)
//   q        what somebody wants, as they would say it
//   w        more words to find it by, in Dutch and English
//   a, s     what it is for, above the steps · or the whole answer in short, only in search results
//   do       the steps: [text, place, done]. See HP_PLACES and hpPlace for a place, HP_DONE for done
//   tip, no  extra hints · the mistake most people make, under "Doesn't it work?"
//   pic      a moving picture (help.css) · keys: the same with the keyboard · also: ids of other topics
//   look,ask something is wrong: a check of the open video (HP_LOOK), and a question with answers
//   has      texts of the app or selectors that must be there, or the topic hides itself
// {Split} is the name of a button, taken from the button's own text; [S] is a key. A topic that names
// a button Clipper doesn't have hides itself (hpHas), so topics may be there before the feature.
const HP_ICONS = {
  scissors: '<circle cx="6.5" cy="7" r="2.6"/><circle cx="6.5" cy="17" r="2.6"/><path d="M8.8 8.5 20 16.5M8.8 15.5 20 7.5"/>',
  start: '<path d="M6 4v16"/><path d="M6 5h11l-2.5 3.5L17 12H6"/>', done: '<path d="m5 12.5 4.5 4.5L19 7.5"/>', fix: '<path d="M12 4 2.8 19.5h18.4L12 4Z"/><path d="M12 10v4.5M12 17v.1"/>',
  keys: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.1M11 10h.1M15 10h.1M8 14h8"/>', tour: '<circle cx="12" cy="12" r="8.5"/><path d="m15.5 8.5-2 5-5 2 2-5 5-2Z"/>',
};
// Words that say nothing about what somebody is looking for.
const HP_SKIP = new Set("de het een en of ik je mijn m'n me mij in op van te is zijn hoe kan kun wat waar dat dit die er aan bij voor met om naar moet moeten wil willen doe doen gaat gaan maak maken zo ook nog heb hebben krijg dan als wel maar over uit door the a an and or i my me to in on of is are how do does can what where it this that with for want make get have at be so don t s from iemand somebody ander andere another other mn graag even please help hallo zetten zet veranderen verander change put video filmpje film".split(" "));
const HP_GROUPS = [
  ["start", K("Getting started"), "start"],
  ["cut", K("Cutting and moving"), "split"],
  ["view", K("Picture and zoom"), "zoom"],
  ["text", K("Text"), "text"],
  ["sound", K("Sound"), "sound"],
  ["fx", K("Transitions and effects"), "trans"],
  ["cam", K("Camera"), "camera"],
  ["done", K("Finish and share"), "done"],
  ["fix", K("Something is wrong"), "fix"],
];
const HP_TOPICS = [
  { id: "put", in: "start", q: K("Put a clip on the timeline"),
    w: "clip timeline add insert drag tijdlijn toevoegen erbij zetten slepen video invoegen begin beginnen start samen plakken combineren combine together achter elkaar naast",
    s: K("Clips of this month go there by themselves. Took one off? Click it under Clips."),
    a: K("Clips of this month go there by themselves. This is how you put one back."),
    do: [
      [K("Click {Clips} on the left."), "tab:clips"],
      [K("Click a clip. It goes to the place closest to the playhead."), "tab:clips > @new", "put"],
    ],
    tip: [K("You can also drag a clip to the timeline.")],
    no: K("Does it say {In the video}? Then the clip is on the timeline already. Click it and Clipper shows you where."),
    also: ["move", "photo", "cut"] },
  { id: "play", in: "start", q: K("Play and stop the video"),
    w: "play pause stop watch preview afspelen pauze bekijken kijken starten spatie start starten niet",
    do: [
      [K("Click in the time bar where you want to start. It is the bar with the times, above the clips."), "#st-ruler", "moved"],
      [K("Click the play button under the picture. Click it again to stop."), "#st-play", "play"],
    ],
    keys: ["Space"], also: ["line", "full", "choppy"] },
  { id: "line", in: "start", q: K("Go to the exact moment"),
    w: "line playhead frame seek moment second precise streep beeld beeldje seconde precies zoeken springen verplaatsen cursor",
    a: K("The playhead on the timeline shows where you are. Most buttons work at the playhead."),
    do: [
      [K("Click in the time bar, or drag in it."), "#st-ruler", "moved"],
      [K("The two buttons next to the play button go one frame back or on."), "#st-next-f"],
    ],
    tip: [K("[←] and [→] go one frame. With [Shift] they go one second."), K("[Home] goes to the start, [End] to the end.")],
    also: ["tlzoom", "play"] },
  { id: "tlzoom", in: "start", q: K("Look closer at the timeline"),
    w: "timeline zoom scroll small big tijdlijn klein groot smal inzoomen uitzoomen scrollen alles overzicht",
    a: K("This only changes what you see. Your video stays the same."),
    do: [
      [K("Click + at the right above the timeline to see the clips bigger."), "#st-in"],
      [K("Click − to see more of your video."), "#st-out"],
    ],
    tip: [K("Hold [Ctrl] and turn the wheel of your mouse. That is the fastest."), K("{Show all} makes your whole video fit. That button isn't there in a small window.")],
    keys: ["+", "−"], also: ["line"] },
  { id: "undo", in: "start", q: K("I did something wrong"),
    w: "undo mistake back redo accident ongedaan fout fouten terug kwijt per ongeluk herstellen terugdraaien verpest herstel foutje",
    s: K("Click Undo, as often as you like. Older versions are behind the three dots."),
    do: [
      [K("Click the arrow to the left at the top. Each click takes back one change."), "#st-undo"],
    ],
    tip: [K("Gone too far back? Click the arrow to the right, or press [Ctrl+Y].")],
    no: K("After you close the editor you can't undo any more. Then take an older version."),
    keys: ["Ctrl+Z"], also: ["versions", "copy"] },
  { id: "versions", in: "start", q: K("Go back to an older version"),
    w: "version history yesterday restore backup versie geschiedenis gisteren eerder herstellen vorige oud",
    a: K("Clipper keeps a version of your video every few minutes while you work."),
    do: [
      [K("Click the three dots at the top."), "#st-more"],
      [K("Click {Older versions}."), "#st-more > =Older versions"],
      [K("Click a time. Your video looks like it did then."), "#st-more > .share-opt", "edit"],
    ],
    no: K("Is it the wrong one? Press [Ctrl+Z] and choose another time."),
    also: ["undo", "copy"] },
  { id: "saved", in: "start", q: K("Do I have to save?"),
    w: "save saving close stop lost opslaan bewaren sluiten afsluiten stoppen verdergaan verder werken later kwijtraken automatisch kwijt",
    a: K("No. Clipper saves every change by itself. At the top it says {Saved}. You can close the editor at any moment and go on later."),
    do: [
      [K("At the top left you go back. Your video is there when you come back."), "#st-back", "next"],
    ],
    no: K("Does it say {Not saved}? Then your drive may be full. Delete something and change one thing in your video."),
    also: ["export", "versions"] },
  { id: "name", in: "start", q: K("Give your video a name"),
    w: "name rename title naam hernoemen titel noemen",
    do: [
      [K("Click the name at the top left."), "#st-name"],
      [K("Type a new name and press [Enter]."), "#st-name", "name"],
    ],
    also: ["saved"] },
  { id: "copy", in: "start", q: K("Try something without risk"),
    w: "copy duplicate project try experiment kopie kopieren project proberen testen oefenen veilig",
    a: K("Make a copy of your whole video. The first one stays as it is."),
    do: [
      [K("Click the three dots at the top."), "#st-more"],
      [K("Click {Make a copy}. You are in the copy right away."), "#st-more > =Make a copy"],
    ],
    also: ["versions", "undo"] },
  { id: "throw", in: "start", q: K("Throw this video away"),
    w: "delete remove project video start over verwijderen weggooien project opnieuw beginnen leeg",
    a: K("Only the timeline goes. Your clips stay."),
    do: [
      [K("Click the three dots at the top."), "#st-more"],
      [K("Hold {Delete this video} until the edge is full."), "#st-more > =Delete this video", "next"],
    ],
    also: ["copy", "remove"] },
  { id: "panels", in: "start", q: K("Make a panel wider, or close it"),
    w: "panel layout wide narrow hide space paneel panelen breder smaller dicht weg kwijt ruimte indeling zijkant",
    has: ["Close the panel"],
    do: [
      [K("Drag the edge between the panel and the picture.")],
      [K("Click the small arrow on that edge to close the panel. Click it again and it is back.")],
    ],
    tip: [K("Double-click the edge and it is as it was.")],
    no: K("Is the panel gone? Click a tab on the left and it is back."),
    also: ["tlhigh"] },
  { id: "tlhigh", in: "start", q: K("Make the timeline higher or lower"),
    w: "timeline height bigger room tijdlijn hoger lager hoogte ruimte beeld groter",
    has: ["Height of the timeline"],
    do: [
      [K("Drag the edge above the timeline up or down."), "#tl-grip", "next"],
    ],
    tip: [K("Double-click the edge and it is as it was.")],
    also: ["tlzoom"] },
  { id: "adjust", in: "start", q: K("Find the settings in a small window"),
    w: "settings gone small window adjust panel instellingen kwijt klein venster aanpassen rechts weg",
    has: ["Adjust"],
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click {Adjust} at the bottom left."), "#la-adjust", "next"],
    ],
    no: K("In a big window the settings are always on the right."),
    also: ["panels"] },
  { id: "jkl", in: "start", q: K("Go through your video faster"),
    w: "jkl fast forward rewind speed play snel doorspoelen terugspoelen afspelen sneller spoelen",
    has: ["Play around the playhead"],
    do: [
      [K("Press [L] to play. Press it again and it goes faster.")],
      [K("[J] goes back, [K] stops.")],
      [K("[↑] and [↓] jump from cut to cut.")],
    ],
    no: K("The speed is only for looking. Your video stays as it was."),
    also: ["play", "line"] },
  { id: "editors", in: "start", q: K("Simple or Advanced?"),
    w: "basic normal advanced simple level mode editor more buttons gone missing basic normaal geavanceerd eenvoudig simpel stand knop weg kwijt meer opties",
    has: ["Which editor"],
    a: K("You choose it in Settings, under Editor. Simple is for cutting a clip and putting clips together, Advanced has everything. Your video stays the same."),
    no: K("Can't find a button? Then it is in Advanced."),
    also: ["setgone", "grey"] },
  { id: "rightclick", in: "start", q: K("See everything you can do with a clip"),
    w: "right click menu context rechtermuisknop rechtermuis menu rechts klikken opties",
    has: ["What you can do here"],
    do: [
      [K("Click a clip with the right mouse button."), "@clip", "menu"],
      [K("Choose what you want. The key is behind it.")],
    ],
    also: ["many"] },
  { id: "overview", in: "start", q: K("Find your way in a long video"),
    w: "overview minimap scroll long everything overzicht lange video balk hele alles zoeken",
    has: ["Everything in view / back"],
    do: [
      [K("Zoom in on the timeline with the + button."), "#st-in"],
      [K("Drag the box in the narrow bar under the timeline."), "#tm-map", "next"],
    ],
    tip: [K("[0] shows everything. Press it again to go back.")],
    also: ["tlzoom"] },
  { id: "openfile", in: "start", q: K("Open a project from a friend"),
    w: "project file open friend other pc import project bestand openen vriend andere pc dubbelklikken",
    has: ["Let go to open it"],
    a: K("Double-click the file, or drag it into Clipper."),
    no: K("Your own video isn't gone. It is saved, and you can open it again."),
    also: ["otherpc"] },
  { id: "ownclips", in: "start", q: K("Use your own clips"),
    w: "own mine my clips friends eigen mijn clips vrienden zoeken vinden",
    has: ["From friends", "My clips"],
    do: [
      [K("Click {Clips} on the left."), "tab:clips"],
      [K("Choose {My clips} or {From friends}."), "tab:clips > =My clips", "next"],
    ],
    also: ["put"] },
  { id: "binned", in: "start", q: K("Get a deleted video back"),
    w: "deleted removed restore undo trash bin verwijderd weg terughalen terugzetten prullenbak herstellen kwijt",
    has: ["Recently deleted"],
    do: [
      [K("Click the button at the top left to go back."), "#st-back", "next"],
      [K("Open {Recently deleted} and put the video back.")],
    ],
    also: ["versions", "throw"] },
  { id: "star", in: "start", q: K("Remember your best clips"),
    w: "star favourite best clip ster favoriet beste clips bewaren onthouden jaar",
    has: ["Best clip"],
    a: K("Give a good clip a star. At the end of the year you have your best clips together."),
    also: ["put"] },
  { id: "year", in: "start", q: K("Make one video of the whole year"),
    w: "year recap compilation months best jaar jaarvideo jaarcompilatie maanden heel jaaroverzicht december",
    has: ["Month card"],
    do: [
      [K("Click the button at the top left to go back."), "#st-back", "next"],
      [K("Choose the video of the year, and which clips come along.")],
      [K("Choose what comes between the months, like a {Month card}.")],
    ],
    no: K("The videos of the months stay as they are."),
    also: ["star"] },
  { id: "cut", in: "cut", q: K("Cut a piece out of a clip"),
    w: "cut split trim boring part middle knippen splitsen inkorten eruit saai stuk stukje midden wegknippen uitknippen",
    s: K("Put the playhead where the piece starts and click Split. Do the same where it ends. Click the piece in the middle and press Delete."),
    do: [
      [K("Put the playhead where the piece starts. Click in the time bar."), "#st-ruler", "moved"],
      [K("Click {Split}."), "#st-split", "more"],
      [K("Put the playhead where the piece ends."), "#st-ruler", "moved"],
      [K("Click {Split} again."), "#st-split", "more"],
      [K("Click the piece in the middle."), "@before", "sel1"],
      [K("Click the bin. The rest closes up by itself."), "#st-del", "less"],
    ],
    no: K("Is {Split} grey? Then the playhead is at the edge of a clip. Put it in the middle of the clip."),
    pic: "cut", keys: ["S", "Del"], also: ["short", "quick", "split"] },
  { id: "short", in: "cut", q: K("Make a clip shorter"),
    w: "shorter trim edge length inkorten korter begin einde rand lengte kleiner langer stukje eraf afhalen te lang afkappen kort",
    s: K("Drag the left or right edge of the clip. You can always drag it back."),
    do: [
      [K("Click the clip. Its edges turn blue."), "@clip"],
      [K("Drag the right edge to the left. The picture shows where the clip ends."), "@clip > @edge", "edit"],
    ],
    tip: [K("The left edge makes the start shorter.")],
    no: K("Does the whole clip move? Then you took the middle. Take the very edge."),
    pic: "trim", also: ["regain", "quick", "cut"] },
  { id: "regain", in: "cut", q: K("Get back a piece you cut off"),
    w: "back restore longer extend terughalen terug langer weggeknipt afgeknipt herstellen",
    a: K("Nothing is really gone. The whole clip is still there behind the edges."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Drag its edge outwards until you see the piece again."), "@clip > @edge", "edit"],
    ],
    also: ["short", "undo"] },
  { id: "quick", in: "cut", q: K("Cut off the start or end with one key"),
    w: "fast quick begin end trim q w snel begin einde toets wegknippen sneller",
    do: [
      [K("Put the playhead in the clip, where it should start."), "#st-ruler", "moved"],
      [K("Press [Q]. Everything before the playhead in this clip is gone."), "", "edit"],
    ],
    tip: [K("[W] does the same with everything after the playhead.")],
    keys: ["Q", "W"], also: ["short", "cut"] },
  { id: "split", in: "cut", q: K("Split a clip in two"),
    w: "split cut half two parts splitsen knippen delen helft tweeen los opdelen doormidden tweeën twee halveren",
    a: K("You need this to change only one part, such as the speed or the sound."),
    do: [
      [K("Put the playhead where you want to cut."), "#st-ruler", "moved"],
      [K("Click {Split}."), "#st-split", "more"],
    ],
    pic: "cut", keys: ["S"], also: ["cut", "speed"] },
  { id: "remove", in: "cut", q: K("Take a clip out of the video"),
    w: "delete remove clip verwijderen weghalen weg wissen clip eruit halen weggooien verwijder dubbel",
    a: K("The clip only leaves the timeline. The file itself stays."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click the bin."), "#st-del", "less"],
    ],
    tip: [K("Texts that lie on the clip go along. [Ctrl+Z] brings everything back.")],
    keys: ["Del"], also: ["put", "undo"] },
  { id: "move", in: "cut", q: K("Move a clip, or change the order"),
    w: "move drag swap place earlier later verplaatsen slepen omwisselen verschuiven eerder later wisselen volgorde order",
    do: [
      [K("Hold the clip in the middle and drag it to the left or right. The other clips make room."), "@clip", "edit"],
    ],
    no: K("Does the clip get shorter? Then you took the edge. Take it in the middle."),
    pic: "move", also: ["order", "many", "tlzoom"] },
  { id: "order", in: "cut", q: K("Put the clips in the right order"),
    w: "order sort time sequence volgorde sorteren tijd rangschikken juiste goede chronologisch datum",
    s: K("Click In order: all clips go to the moment they were made. Or drag a clip to another place."),
    do: [
      [K("Click {In order}. All clips go to the order in which they were made."), "#st-sort"],
    ],
    no: K("Is the button grey? Then everything is in order already."),
    also: ["move"] },
  { id: "dup", in: "cut", q: K("Use a piece twice"),
    w: "duplicate copy paste repeat again kopie kopieren plakken herhalen dubbel nog een keer dupliceren replay loop",
    do: [
      [K("Click the clip, the text or the sound."), "@clip", "sel"],
      [K("Click {Duplicate}."), "#st-copy", "more"],
    ],
    tip: [K("Somewhere else? Press [Ctrl+C], put the playhead there and press [Ctrl+V].")],
    keys: ["Ctrl+C", "Ctrl+V"], also: ["move", "speed"] },
  { id: "many", in: "cut", q: K("Change several clips at once"),
    w: "select multiple all several ctrl selecteren meerdere allemaal alles tegelijk samen",
    do: [
      [K("Click the first clip."), "@clip"],
      [K("Hold [Ctrl] and click the other clips."), "#st-tl", "many"],
    ],
    tip: [K("[Ctrl+A] selects all your clips."), K("On the right you now change the {Volume} of all of them. You can also drag or delete them together.")],
    also: ["loud", "remove"] },
  { id: "speed", in: "cut", q: K("Make a clip slower or faster"),
    w: "speed slow motion slowmo fast snelheid slowmotion langzaam langzamer vertragen versnellen sneller tempo afspelen",
    s: K("Click the clip and pick a Speed on the right. The sound goes along."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Choose under {Speed}. ½× is slow motion, 2× is twice as fast."), "@clip > =Speed", "edit"],
    ],
    tip: [K("Only one moment slower? {Split} the clip before and after it first.")],
    no: K("The sound gets slower too. Turn its {Volume} down and put music under it."),
    pic: "speed", also: ["split", "loud"] },
  { id: "askorder", in: "cut", q: K("Clipper asks about the order"),
    w: "order warning careful time date wrong volgorde waarschuwing let op melding tijd datum afwijken",
    has: ["Careful: this is not the right order"],
    a: K("Clips normally stand in the order they were made. If you put one somewhere else, Clipper asks first. Back to its place undoes it."),
    also: ["order", "move"] },
  { id: "range", in: "cut", q: K("Take out a boring piece quickly"),
    w: "in out range remove boring middle piece i o stuk weg saai eruit knippen midden begin einde",
    has: ["Throw the chosen piece away"],
    do: [
      [K("Put the playhead where the boring piece begins."), "#st-ruler", "moved"],
      [K("Press [I].")],
      [K("Put the playhead where it ends."), "#st-ruler", "moved"],
      [K("Press [O], and then [Delete].")],
    ],
    no: K("Wrong piece? Drag its edges, or press [Esc]."),
    pic: "cut", also: ["cut", "quick"] },
  { id: "magnet", in: "cut", q: K("Clips jump to the wrong place"),
    w: "magnet snap stick jump magneet plakken springt verspringt vast precies slepen",
    has: ["Magnet on / off"],
    a: K("While you drag, edges stick to each other. That is handy, but not always."),
    do: [
      [K("Click {Magnet} above the timeline to switch it off."), "#tm-snap"],
    ],
    tip: [K("Only for a moment? Hold [Ctrl] while you drag.")],
    also: ["move", "tlzoom"] },
  { id: "pastelook", in: "cut", q: K("Give other clips the same settings"),
    w: "copy settings paste attributes same look all clips instellingen eigenschappen kopieren plakken zelfde hetzelfde overnemen",
    has: ["Give settings to other clips"],
    do: [
      [K("Click the clip that is right."), "@clip"],
      [K("Click {Copy style} above the timeline, and choose what goes along."), "#tm-give"],
      [K("Click the other clips. Press [Esc] when you are done.")],
    ],
    no: K("[Ctrl+V] pastes the whole clip. [Alt+V] takes the brush: that only gives the settings."),
    also: ["many", "order"] },
  { id: "swap", in: "cut", q: K("Swap a clip for another one"),
    w: "replace swap other clip vervangen ruilen wisselen andere clip omruilen",
    has: ["Replace with another clip…"],
    do: [
      [K("Click the clip with the right mouse button."), "@clip", "menu"],
      [K("Choose {Replace with another clip…} and pick one. Text and effects stay."), "=Replace with another clip…"],
    ],
    also: ["pastelook"] },
  { id: "slip", in: "cut", q: K("Show another moment of the same clip"),
    w: "slip slide roll cut shift content moment verschuiven inhoud ander stuk schuiven knip verplaatsen",
    has: ["Choose another moment"],
    do: [
      [K("Hold [Alt] and drag the clip to the left or right."), "@clip", "edit"],
    ],
    tip: [K("Drag the round button between two clips to move only the cut.")],
    no: K("Doesn't it go further? Then there is no more recording on that side."),
    also: ["short", "regain"] },
  { id: "slowhere", in: "cut", q: K("Show one moment in slow motion"),
    w: "slow motion moment part ramp slowmo langzaam vertragen stukje even één moment",
    has: ["Slow moment here"],
    do: [
      [K("Put the playhead on the moment."), "#st-ruler", "moved"],
      [K("Click the clip under the playhead."), "@clip"],
      [K("Click {Slow moment here} on the right."), "@sel > =Slow moment here", "edit"],
    ],
    tip: [K("Drag the blue block on the clip to move it, or drag its end to make it longer.")],
    also: ["speed"] },
  { id: "clipoff", in: "cut", q: K("Try your video without a clip"),
    w: "disable off hide without try clip uitzetten uit verbergen zonder proberen bewaren twijfel",
    has: ["Switch off, but keep it"],
    do: [
      [K("Click the clip."), "@clip"],
      [K("Press [D]. The clip is off, but you don't lose it."), "", "edit"],
    ],
    tip: [K("Click the small button on that spot to switch it on again.")],
    also: ["remove"] },
  { id: "zoom", in: "view", q: K("Zoom in on something"),
    w: "zoom close up enlarge kill inzoomen dichterbij uitzoomen groter dichtbij vergroten",
    s: K("Click the clip, put the playhead at the moment, and click Zoom in here. Then click in the video on what you want to see. It zooms out by itself."),
    do: [
      [K("Put the playhead at the moment you want to zoom in."), "#st-ruler", "moved"],
      [K("Click the clip."), "@clip"],
      [K("Click {Zoom in here} on the right."), "@clip > =Zoom in here", "zoomed"],
      [K("Click in the video where to zoom."), "#st-frame", "edit"],
    ],
    tip: [K("It zooms out by itself.")],
    pic: "zoom", also: ["zoomset", "size"] },
  { id: "zoomset", in: "view", q: K("Change a zoom or take it away"),
    w: "zoom longer closer remove change stop zoom aanpassen langer korter dichterbij weghalen verwijderen sneller weg sterker verder",
    do: [
      [K("Click the block with the magnifying glass at the bottom of the clip."), "@clip > @zoom", "zoomed"],
      [K("On the right you change {How close} and {How long}."), "@clip > @zoom > =How close", "next"],
      [K("{Zoom in and out time} is how smoothly it goes."), "@clip > @zoom > =Zoom in and out time", "next"],
      [K("{Remove this zoom} takes it away."), "@clip > @zoom > =Remove this zoom", "next"],
    ],
    tip: [K("You can drag the block on the clip too. Drag its end to make the zoom longer.")],
    also: ["zoom"] },
  { id: "bars", in: "view", q: K("Get rid of the black bars"),
    w: "black bars fill crop border edge zwarte balken randen rand vullen bijsnijden scherm vullend zijkant",
    s: K("Click the clip and pick Fill the screen on the right. A bit of the top and bottom falls off."),
    do: [
      [K("Click the clip that has the bars."), "@clip"],
      [K("Choose {Fill the screen} on the right. A bit of the top and bottom falls off."), "@clip > =Fill the screen"],
    ],
    no: K("Is that button not there? Then this clip fills the screen already."),
    also: ["size"] },
  { id: "size", in: "view", q: K("Make the picture bigger, smaller or crooked"),
    w: "size bigger smaller rotate turn position move grootte groter kleiner draaien kantelen plek verplaatsen schalen scheef recht foto",
    do: [
      [K("Click the clip."), "@clip"],
      [K("Open {More: size, place, crop} on the right."), "@clip > =More: size, place, crop"],
      [K("Drag {Size} or {Turn}."), "@clip > =More: size, place, crop > =Size", "edit"],
    ],
    tip: [K("Then drag the picture itself to its place in the video.")],
    no: K("Did it go wrong? Click {Reset}."),
    also: ["crop", "zoom"] },
  { id: "crop", in: "view", q: K("Cut off a side of the picture"),
    w: "crop cut side edge hide bijsnijden afsnijden kant rand wegsnijden verbergen links rechts boven onder",
    do: [
      [K("Click the clip or the photo."), "@clip", "sel"],
      [K("Open {More: size, place, crop} on the right."), "=More: size, place, crop"],
      [K("Drag {Crop left}, or one of the other three sides."), "=More: size, place, crop > =Crop left", "edit"],
    ],
    also: ["bars", "size"] },
  { id: "photo", in: "view", q: K("Add a photo"),
    w: "photo picture image logo overlay png meme foto plaatje afbeelding logo erover plaatjes screenshot",
    s: K("Click Add photos or videos and pick a file. Drag it to its place in the video."),
    do: [
      [K("Put the playhead where the photo should appear."), "#st-ruler", "moved"],
      [K("Click {Photos} on the left."), "tab:photos"],
      [K("Click {Add photos or videos} and choose a file."), "tab:photos > =Add photos or videos", "more"],
      [K("Drag the photo in the video to its place. The dot at the corner makes it bigger."), "@over > @box", "edit"],
    ],
    pic: "over", also: ["photolong", "photopiece", "place"] },
  { id: "photopiece", in: "view", q: K("A photo or video between two clips"),
    w: "photo video intro outro between full screen piece foto video tussen los stuk intro outro schermvullend beginscherm",
    do: [
      [K("Click {Photos} on the left."), "tab:photos"],
      [K("Is the file not there yet? Click {Add photos or videos} first."), "tab:photos > =Add photos or videos", "next"],
      [K("Drag it from the left onto your clips and let go between two of them."), "tab:photos > =Add photos or videos > #st-panel .st-clip", "more"],
    ],
    tip: [K("Does it lie over your clips already? Click it and then {Put between the clips}, at the bottom right.")],
    also: ["photo", "photolong"] },
  { id: "photolong", in: "view", q: K("Show a photo or text longer"),
    w: "photo text duration longer shorter foto tekst duur langer korter blijven staan lang verdwijnt",
    do: [
      [K("Click the photo or text on the timeline."), "@over", "sel"],
      [K("Drag its right edge further to the right."), "@over > @edge", "edit"],
    ],
    also: ["photo", "text"] },
  { id: "place", in: "view", q: K("Put a photo, text or video in its place"),
    w: "position place corner middle move picture in picture plek plaats hoek midden verplaatsen positie boven onder beeld in beeld staat verkeerd logo",
    do: [
      [K("Click the photo, text or video on the timeline."), "@over", "sel"],
      [K("Drag it in the video. In the middle it sticks for a moment."), "@over > @box", "edit"],
    ],
    tip: [K("Under {Place} on the right are nine boxes: a click puts it in that corner.")],
    no: K("Don't you see it in the video? Put the playhead on it first."),
    also: ["see", "photolong"] },
  { id: "see", in: "view", q: K("Make a photo or video see-through"),
    w: "transparent opacity logo watermark doorzichtig transparant doorschijnend watermerk",
    do: [
      [K("Click the photo or video on the timeline."), "@over"],
      [K("Drag {Transparency} under {Place}."), "@over > =Transparency", "edit"],
    ],
    also: ["place"] },
  { id: "full", in: "view", q: K("Watch in full screen"),
    w: "full screen big watch volledig scherm groot kijken schermvullend beeldvullend vullend f11",
    do: [
      [K("Click the button with four corners, at the right under the picture."), "#st-full", "next"],
    ],
    tip: [K("[Esc] goes back.")],
    also: ["play"] },
  { id: "shot", in: "view", q: K("Save a picture of the video"),
    w: "screenshot picture frame save photo thumbnail camera schermafbeelding beeld opslaan foto plaatje",
    do: [
      [K("Put the playhead on the right moment."), "#st-tl", "next"],
      [K("Click the camera button, at the right under the picture."), "#st-shot", "next"],
    ],
    a: K("It is in the folder Screenshots, with your clips."), keys: ["P"],
    also: ["full"] },
  { id: "zoommove", in: "view", q: K("Let the zoom follow somebody"),
    w: "zoom follow move pan keyframe track volgen meebewegen beweegt mee inzoomen persoon",
    has: ["Move along"],
    do: [
      [K("Click a zoom on your clip."), "@clip > @zoom", "zoomed"],
      [K("Click {Move along} on the right."), "=Move along", "edit"],
      [K("Click in the video where the zoom has to end."), "#st-frame", "edit"],
    ],
    no: K("Is the movement too fast? Make the zoom longer."),
    also: ["zoom", "zoomset"] },
  { id: "stickers", in: "view", q: K("Add an emoji or an arrow"),
    w: "sticker emoji arrow circle shape sticker emoji pijl cirkel vorm smiley plaatje",
    has: ["Stickers"],
    do: [
      [K("Put the playhead where it should appear."), "#st-ruler", "moved"],
      [K("Click {Photos} on the left and choose one under {Stickers}."), "tab:photos > =Stickers", "more"],
      [K("Drag it to its place in the video."), "@over > @box", "edit"],
    ],
    pic: "over", also: ["photo"] },
  { id: "text", in: "text", q: K("Add text"),
    w: "text title letters words write type tekst titel letters woorden schrijven typen erbij zetten erin plaatsen",
    s: K("Put the playhead where the text should start and click a style. Type on the right, drag the text in the video."),
    do: [
      [K("Put the playhead where the text should start."), "#st-ruler", "moved"],
      [K("Click {Text} on the left."), "tab:text"],
      [K("Click a style. The text is in your video right away."), "tab:text > .st-preset", "more"],
      [K("Type your own words on the right."), "@text > #st-inspect textarea", "edit"],
      [K("Drag the text in the video to its place."), "@text > @box", "edit"],
    ],
    pic: "text", also: ["textlook", "font", "photolong", "textgone"] },
  { id: "textlook", in: "text", q: K("Another color, edge or size for a text"),
    w: "color size edge outline box background text kleur grootte groter kleiner rand omlijning achtergrond vlak tekst letters leesbaar bigger smaller make change veranderen dik dikker dun dunner vet schuin lettergrootte bold thicker italic",
    do: [
      [K("Click the text on the timeline."), "@text"],
      [K("Under {Look} you choose {Size}, {Color} and {Edge}."), "@text > =Look", "edit"],
    ],
    tip: [K("Hard to read? {Background} puts a color behind the words.")],
    also: ["font", "place"] },
  { id: "font", in: "text", q: K("Choose another font"),
    w: "font typeface letter style lettertype font letters schrift stijl mooier",
    do: [
      [K("Click the text on the timeline."), "@text"],
      [K("Click a font under {Font}."), "@text > =Font", "edit"],
    ],
    tip: [K("{Fonts of this PC} shows all the fonts you have.")],
    also: ["textlook"] },
  { id: "subs", in: "text", q: K("Show what somebody says"),
    w: "subtitles captions speech talk ondertitels ondertiteling ondertitelen praten zeggen gesprek woorden praat vertaling",
    a: K("You type it yourself: one text for each sentence."),
    do: [
      [K("Put the playhead where the sentence starts."), "#st-ruler", "moved"],
      [K("Click {Text} on the left."), "tab:text"],
      [K("Click {Subtitle}."), "tab:text > =Subtitle", "more"],
      [K("Type the sentence on the right."), "@text > #st-inspect textarea", "edit"],
    ],
    tip: [K("The next sentence: put the playhead there, press [Ctrl+C] and [Ctrl+V], and type the new words. So it looks the same.")],
    also: ["photolong", "textlook"] },
  { id: "music", in: "sound", q: K("Add music or a sound"),
    w: "music sound audio song mp3 effect background muziek geluid liedje nummer mp3 achtergrond achtergrondmuziek toevoegen onder insert put spotify youtube lied liedjes",
    s: K("Click Add sound and pick a file. Click it on the timeline to make it softer."),
    do: [
      [K("Put the playhead where the music should start."), "#st-ruler", "moved"],
      [K("Click {Sound} on the left."), "tab:sound"],
      [K("Click {Add sound} and choose a file on your PC."), "tab:sound > =Add sound", "more"],
      [K("Is it too loud? Drag {Volume} on the right to the left."), "@sound > =Volume", "next"],
    ],
    tip: [K("Use music you are allowed to use. YouTube can block a video with a well-known song.")],
    pic: "music", also: ["musicvol", "musicend", "soundfade"] },
  { id: "musicvol", in: "sound", q: K("The music is too loud"),
    w: "music loud soft background muziek hard zacht harder zachter overstemt hoor stemmen niet achtergrond",
    do: [
      [K("Click the music. It is the green bar under your clips."), "@sound"],
      [K("Drag {Volume} on the right. Try 20% when somebody is talking."), "@sound > =Volume", "edit"],
    ],
    also: ["music", "loud", "musicpart"] },
  { id: "musicpart", in: "sound", q: K("Make the music softer for a moment"),
    w: "duck talk voice softer part moment muziek even zachter praten stem deel stukje tijdelijk",
    do: [
      [K("Click the music."), "@sound"],
      [K("Put the playhead where it should get softer. Click in the time bar."), "#st-ruler", "moved"],
      [K("Click {Split}."), "#st-split", "more"],
      [K("Put the playhead where it may get louder again and click {Split} once more."), "#st-split", "more"],
      [K("Click the piece in the middle and drag its {Volume} to the left."), "@sound > =Volume", "edit"],
    ],
    also: ["musicvol", "soundfade"] },
  { id: "musicend", in: "sound", q: K("Let the music stop sooner"),
    w: "music end stop shorter cut trim muziek einde stoppen korter eerder afkappen loopt door te lang stopt niet",
    do: [
      [K("Click the music."), "@sound"],
      [K("Drag its right edge to the left."), "@sound > @edge", "edit"],
    ],
    tip: [K("Put the playhead at the end of your last clip first. The edge then sticks to it.")],
    also: ["soundfade"] },
  { id: "soundfade", in: "sound", q: K("Let music start and stop softly"),
    w: "fade in out music soft end start muziek zacht beginnen eindigen uitfaden infaden wegsterven langzaam faden",
    do: [
      [K("Click the music."), "@sound"],
      [K("Under {Fade}, drag {In} for the start or {Out} for the end."), "@sound > =Fade", "edit"],
    ],
    also: ["musicend", "fade"] },
  { id: "loud", in: "sound", q: K("Make a clip louder or softer"),
    w: "volume loud soft quiet level harder zachter geluid volume hard zacht stil slecht verstaan",
    s: K("Click the clip and drag Volume on the right. With Volume per sound you change the game and the voices apart."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Drag {Volume} on the right. 100% is as it was recorded."), "@clip > =Volume", "edit"],
    ],
    pic: "loud", also: ["apart", "mute", "even"] },
  { id: "apart", in: "sound", q: K("Game softer, voices louder"),
    w: "game voices discord mic microphone separate track voice game stem stemmen discord microfoon apart los verstaan praten vrienden zachter",
    a: K("Clipper records the game, Discord and your microphone apart. So you can change each of them."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click {Volume per sound} on the right."), "@clip > =Volume per sound", "edit"],
      [K("Now every sound has its own slider. Drag the game to the left."), "@clip > =Back to one volume", "next"],
    ],
    no: K("Is that button not there? Then this clip has only one sound, with everything in it."),
    also: ["loud", "mute"] },
  { id: "mute", in: "sound", q: K("Turn off the sound of a clip"),
    w: "mute silent off sound dempen stil uit uitzetten geluid geluidloos",
    do: [
      [K("Click the clip."), "@clip"],
      [K("Drag {Volume} all the way to the left, to 0%."), "@clip > =Volume", "edit"],
    ],
    tip: [K("All clips at once: press [Ctrl+A] first.")],
    also: ["loud", "apart", "music"] },
  { id: "even", in: "sound", q: K("One clip is much louder than the other"),
    w: "difference equal level normalize loud soft verschil gelijk even hard clips harder zachter ongelijk",
    do: [
      [K("Click the clip that is too loud."), "@clip"],
      [K("Drag {Volume} to the left and listen again."), "@clip > =Volume", "edit"],
    ],
    tip: [K("Start with the softest clip and make the others the same.")],
    also: ["loud", "apart"] },
  { id: "equal", in: "sound", q: K("Every clip just as loud"),
    w: "normalize loudness equal same volume even hard gelijk verschil volume hetzelfde alle clips harder zachter normaliseren",
    has: ["Equally loud"],
    do: [
      [K("Click {Sound} on the left."), "tab:sound"],
      [K("Choose {Normal} under {All clips equally loud}. That is right for YouTube."), "tab:sound > =All clips equally loud", "edit"],
    ],
    no: K("Is one clip still too loud? Click it and drag {Volume}. Music doesn't change with it."),
    pic: "loud", also: ["loud", "kinds"] },
  { id: "soundline", in: "sound", q: K("Make only a piece softer"),
    w: "part volume line point keyframe duck stukje deel zachter harder lijn punt even schreeuwt schreeuw plots",
    has: ["Make a part softer or louder"],
    do: [
      [K("Click {Sound} on the left. The waves on the timeline get big."), "tab:sound"],
      [K("Click the clip."), "@clip"],
      [K("Click {Make a part softer or louder} on the right."), "@clip > =Make a part softer or louder", "edit"],
      [K("Drag that piece of the line down: softer. Up: louder."), "@clip", "next"],
    ],
    no: K("Rid of a point? Double-click it."),
    also: ["loud"] },
  { id: "fadegrip", in: "sound", q: K("Fade by dragging on the timeline"),
    w: "fade handle corner drag vervagen bolletje hoek slepen zacht beginnen eindigen",
    has: ["Drag inwards: it fades in"],
    do: [
      [K("Go over a clip with your mouse."), "@clip", "next"],
      [K("Drag the dot in the top corner inwards."), "@clip", "next"],
    ],
    no: K("On a clip the picture fades along, to black."),
    pic: "fade", also: ["fade", "soundfade"] },
  { id: "meter", in: "sound", q: K("Is my video too loud?"),
    w: "meter level clipping too loud red geluidsmeter meter te hard rood groen kraakt kraken overstuurd",
    has: ["Loudness"],
    do: [
      [K("Play your video."), "#st-play", "play"],
      [K("Look at the bar under the picture. Green is right, red is too loud."), "#au-meter", "next"],
    ],
    no: K("The bar only moves while the video plays."),
    also: ["loud"] },
  { id: "kinds", in: "sound", q: K("The game softer in all clips at once"),
    w: "game discord microphone music all mix balance alle clips tegelijk game discord microfoon stemmen mengen balans",
    has: ["Volume per kind"],
    do: [
      [K("Click {Sound} on the left."), "tab:sound"],
      [K("Under {Volume per kind}, drag the slider of the game to the left."), "tab:sound > =Volume per kind", "edit"],
    ],
    tip: [K("The headphones let you hear only that kind.")],
    no: K("Does a clip have only one sound? Then Clipper can't take the game and the voices apart."),
    also: ["apart", "equal"] },
  { id: "duck", in: "sound", q: K("Music softer when somebody talks"),
    w: "ducking duck music voice talk automatic zachter praten stem muziek vanzelf onder verstaan verstaanbaar",
    has: ["Music softer while you talk"],
    do: [
      [K("Put music on the timeline first."), "tab:sound", "next"],
      [K("Choose {Normal} under {Music softer while you talk}."), "tab:sound > =Music softer while you talk", "edit"],
    ],
    no: K("Clipper listens to Discord and your microphone. A clip without those doesn't count."),
    pic: "music", also: ["music", "musicvol"] },
  { id: "musicfit", in: "sound", q: K("Let the music stop with the video"),
    w: "music end long stop length muziek einde te lang stoppen tegelijk loopt door zwart",
    has: ["Until the end of the video"],
    do: [
      [K("Click the music on the timeline."), "@sound"],
      [K("Click {Until the end of the video} on the right."), "@sound > =Until the end of the video", "edit"],
    ],
    no: K("Did you add or remove clips after that? Click it again."),
    also: ["musicend", "soundfade"] },
  { id: "loosen", in: "sound", q: K("Let the sound go on under the next clip"),
    w: "detach separate audio extract sound split losmaken los geluid doorlopen apart scheiden loskoppelen",
    has: ["Loosen the sound from the clip"],
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click {Loosen the sound from the clip} on the right."), "@clip > =Loosen the sound from the clip", "edit"],
      [K("Drag the edge of the sound under the clip."), "@sound", "next"],
    ],
    no: K("Changed your mind? Click {Put the sound back in the clip}."),
    also: ["soundfade"] },
  { id: "voice", in: "sound", q: K("Talk over your video"),
    w: "voice over record microphone narrate stem inspreken opnemen praten microfoon commentaar voice-over",
    has: ["Record your voice"],
    do: [
      [K("Put the playhead where you want to start talking."), "#st-ruler", "moved"],
      [K("Click {Record your voice} in the tab {Sound}, and talk."), "tab:sound > =Record your voice", "next"],
    ],
    no: K("Wear headphones. Otherwise the sound of the video is recorded too."),
    also: ["camera"] },
  { id: "sounds", in: "sound", q: K("Add a funny sound"),
    w: "sound effect meme boom vine airhorn sfx geluidje effect grappig bam plop kort",
    has: ["Put a short sound here"],
    do: [
      [K("Put the playhead on the moment."), "#st-ruler", "moved"],
      [K("Click {Sound} on the left and choose a short sound."), "tab:sound", "next"],
    ],
    also: ["music"] },
  { id: "trans", in: "fx", q: K("A smooth change between clips"),
    w: "transition fade between clips overgang overgangen vervagen tussen mooi vloeiend wisselen overlopen",
    s: K("Click the + between two clips and pick one."),
    do: [
      [K("Click the + between two clips. You see it when your mouse is on the timeline."), "@cut"],
      [K("Click a transition on the left. Clipper plays it right away."), "tab:trans > #st-panel .fx-grid, #st-inspect .fx-grid, #st-panel .st-grid, #st-inspect .st-chips"],
    ],
    no: K("Don't you see a +? Then the clips are very small. Click + at the right above the timeline to see them bigger."),
    pic: "trans", also: ["translen", "transall", "transoff"] },
  { id: "translen", in: "fx", q: K("Make a transition longer or shorter"),
    w: "transition length duration slow fast overgang duur lengte langer korter langzamer sneller",
    do: [
      [K("Click the round button between the two clips."), "@cut"],
      [K("Drag {How long} on the right."), "@cut > =How long", "edit"],
    ],
    no: K("Is {How long} not there? Choose a transition on the left first."),
    also: ["trans", "transall"] },
  { id: "transall", in: "fx", q: K("The same transition everywhere"),
    w: "transition all every same clips overgang alle overal allemaal dezelfde clips tegelijk",
    do: [
      [K("Click {Transitions} on the left."), "tab:trans"],
      [K("Click {Crossfade between all clips}."), "tab:trans > =Crossfade between all clips", "edit"],
    ],
    tip: [K("Do you want another one? Choose it at one place and click {Use this one everywhere} on the right.")],
    also: ["trans", "transoff"] },
  { id: "transoff", in: "fx", q: K("Take a transition away"),
    w: "transition remove delete none overgang weghalen verwijderen geen weg uit zonder",
    do: [
      [K("Click the round button between the two clips."), "@cut"],
      [K("Click {None} on the left."), "tab:trans > =None", "next"],
    ],
    keys: ["Del"], also: ["trans"] },
  { id: "fade", in: "fx", q: K("Let a clip fade in or out"),
    w: "fade black begin end vervagen zwart begin einde langzaam faden infaden uitfaden verschijnen verdwijnen donker aflopen",
    s: K("Click the clip and drag In or Out under Fade on the right."),
    a: K("The clip comes out of black, or goes slowly to black. The sound goes along."),
    do: [
      [K("Click the clip."), "@clip"],
      [K("Under {Fade}, drag {In} for the start or {Out} for the end."), "@clip > =Fade", "edit"],
    ],
    pic: "fade", also: ["trans", "soundfade"] },
  { id: "transdir", in: "fx", q: K("Choose which way a transition goes"),
    w: "direction left right up down transition richting kant links rechts omhoog omlaag overgang duwen schuiven",
    has: ["Direction", "Push"],
    do: [
      [K("Click the round button between the two clips."), "@cut"],
      [K("Click {Push} or {Wipe} on the left."), "tab:trans > =Push", "edit"],
      [K("Choose a {Direction} on the right."), "@cut > =Direction", "edit"],
    ],
    no: K("Some transitions have no direction, like {Crossfade}."),
    also: ["trans", "transkey"] },
  { id: "transkey", in: "fx", q: K("Your favourite transition with one key"),
    w: "favourite key t default transition favoriet toets vaste snel overgang zelfde",
    has: ["Put it under the T key"],
    do: [
      [K("Click the round button between two clips."), "@cut"],
      [K("Click {Put it under the T key} on the right."), "@cut > =Put it under the T key"],
      [K("Put the playhead near another cut and press [T].")],
    ],
    also: ["trans", "transall"] },
  { id: "transblock", in: "fx", q: K("Drag a transition longer on the timeline"),
    w: "transition drag block length overgang blok slepen langer korter tijdlijn",
    has: ["Drag to make the transition longer or shorter"],
    do: [
      [K("Drag the side of the transition on the timeline."), "@cut", "next"],
    ],
    also: ["translen"] },
  { id: "look", in: "fx", q: K("Give a clip another look"),
    w: "effect filter colour color look warm cold black white old movie effecten filter kleur kleuren zwart wit oud film warm koud fel mooier",
    has: ["Choose an effect"],
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click {Effects} on the left and choose one."), "tab:effects > .fx-looks", "edit"],
      [K("Too much, or not enough? Change it on the right under {Effects}."), "=Effects", "next"],
    ],
    tip: [K("Hold the button {Hold to compare} to compare.")],
    no: K("An effect is on the whole clip. Only for a piece? {Split} the clip first."),
    pic: "over", also: ["shake", "mirror", "hide"] },
  { id: "shake", in: "fx", q: K("Let the picture shake"),
    w: "shake hit explosion impact schudden trillen klap knal ontploffing bewegen",
    has: ["Shake at this moment"],
    do: [
      [K("Put the playhead on the bang."), "#st-ruler", "moved"],
      [K("Click {Effects} on the left, and {Shake at this moment}."), "tab:effects > =Shake at this moment", "edit"],
    ],
    also: ["look"] },
  { id: "mirror", in: "fx", q: K("Mirror the picture"),
    w: "mirror flip horizontal spiegelen spiegel spiegelbeeld omdraaien andersom",
    has: ["Mirror"],
    do: [
      [K("Click the clip."), "@clip"],
      [K("Click {Effects} on the left, and {Mirror}."), "tab:effects > =Mirror", "edit"],
    ],
    no: K("Words in the game are mirrored too."),
    also: ["look"] },
  { id: "hide", in: "fx", q: K("Hide a name or the chat"),
    w: "blur censor hide name chat pixelate private blurren wazig verbergen naam chat onherkenbaar prive censureren blokjes",
    has: ["Add a censor box"],
    do: [
      [K("Put the playhead where the name comes into view."), "#st-ruler", "moved"],
      [K("Click {Effects} on the left, and {Add a censor box}."), "tab:effects > =Add a censor box", "more"],
      [K("Drag the box over the name. The corner makes it bigger."), "#st-frame", "next"],
    ],
    no: K("Look at the whole clip once more. The name can be in another place too."),
    also: ["look"] },
  { id: "freeze", in: "fx", q: K("Let the picture stand still"),
    w: "freeze frame still pause stilstaand beeld bevriezen stilzetten stil pauze",
    has: ["Freeze frame here"],
    do: [
      [K("Put the playhead on the moment."), "#st-ruler", "moved"],
      [K("Click the clip under the playhead."), "@clip"],
      [K("Click {Freeze frame here} on the right."), "@clip > =Freeze frame here", "more"],
    ],
    tip: [K("It is a piece of its own. Drag its edge to make it longer.")],
    also: ["zoom", "slowhere"] },
  { id: "backwards", in: "fx", q: K("Play a clip backwards"),
    w: "reverse backwards rewind achteruit terug andersom omgekeerd terugspoelen",
    has: ["Play backwards"],
    do: [
      [K("Click the clip. Make it short first."), "@clip"],
      [K("Click {Play backwards} on the right."), "@clip > =Play backwards", "next"],
    ],
    no: K("Clipper makes a copy first. With a long clip that takes a while."),
    also: ["speed"] },
  { id: "moving", in: "fx", q: K("Let a text or photo move"),
    w: "animation animate move bounce text photo in out animatie bewegen beweging stuiteren tekst foto binnenkomen vliegen",
    has: ["During"],
    do: [
      [K("Click the text, the photo or the camera."), "@over", "sel"],
      [K("Choose on the right how it comes in, what it does {During} and how it goes."), "=During", "next"],
    ],
    pic: "text", also: ["text", "fade"] },
  { id: "rows", in: "fx", q: K("Change a layer: name, color, height"),
    w: "layer row track name color height add size laag rij naam kleur hoogte grootte toevoegen hernoemen",
    do: [
      [K("Click a name left of the timeline with the right mouse button."), "#st-tracks .tl-head", "menu"],
      [K("Choose what you want to change."), ".tm-menu", "next"],
      [K("Need one more? Click {Layer} at the top."), "#tk-add", "next"],
    ],
    no: K("You can also drag the bottom edge of a name to make the row higher."),
    also: ["loosen", "moving"] },
  { id: "track", in: "fx", q: K("The same effect on everything in a row"),
    w: "track row whole same effect all track rij hele laag zelfde effect overal",
    has: ["Use on the whole track"],
    do: [
      [K("Click something with the effect you want."), "@sel", "sel"],
      [K("Click {Use on the whole track} on the right."), "=Use on the whole track", "edit"],
    ],
    no: K("Does one have to be different? Click it and choose something else there."),
    also: ["moving"] },
  { id: "camera", in: "cam", q: K("Record yourself with the camera"),
    w: "camera webcam record face talk intro opnemen gezicht opname webcam filmen praten jezelf",
    s: K("Click Turn the camera on and then Record. Choose if it comes between two clips or over the clip."),
    do: [
      [K("Click {Camera} on the left."), "tab:camera"],
      [K("Click {Turn the camera on}."), "tab:camera > =Turn the camera on"],
      [K("Under {Where does it go?} you choose {Between the clips} or {Over the clip}."), "tab:camera > =Turn the camera on > =Where does it go?", "next"],
      [K("Click {Record} and talk."), "tab:camera > =Turn the camera on > =Record"],
      [K("Click {Stop and keep it}. Your recording is in the video."), "tab:camera > =Stop and keep it", "more"],
    ],
    tip: [K("Wear a headset with {Over the clip}. Otherwise your microphone also hears the game.")],
    also: ["camplace", "camoff"] },
  { id: "camplace", in: "cam", q: K("Put the camera next to the game"),
    w: "camera corner side place next game hoek naast plek kant camera groot klein game webcam gezicht hoekje",
    s: K("Click the camera video on the timeline. On the right you choose In the corner, Side by side or Only this."),
    do: [
      [K("Click the camera video on the timeline. It lies above your clip."), "@cam"],
      [K("Choose {In the corner}, {Side by side} or {Only this} on the right."), "@cam > =Next to the clip", "edit"],
    ],
    tip: [K("You can also drag the camera in the video.")],
    pic: "corner", also: ["place", "camoff"] },
  { id: "camoff", in: "cam", q: K("Leave the camera out for a moment"),
    w: "camera remove hide off delete part face camera weg weghalen verbergen gezicht uit even stukje webcam stoppen",
    do: [
      [K("Click the camera video on the timeline."), "@cam"],
      [K("Put the playhead where it should go away and click {Split}."), "#st-split", "more"],
      [K("Put the playhead where it may come back and click {Split} again."), "#st-split", "more"],
      [K("Click the piece in the middle and click the bin."), "#st-del", "less"],
    ],
    also: ["camplace", "split"] },
  { id: "camwrong", in: "cam", q: K("The camera does not start"),
    w: "camera not working black blocked privacy discord webcam doet het niet werkt niet geblokkeerd zwart bezet microfoon",
    a: K("Most of the time another program uses the camera, or Windows doesn't allow it."),
    do: [
      [K("Turn your camera off in Discord and other programs.")],
      [K("Is it a loose camera? Pull the plug out and put it back.")],
      [K("Look in Windows: Settings → Privacy → Camera. Apps have to be allowed there. Look under Microphone too.")],
      [K("Click {Turn the camera on} again."), "tab:camera > =Turn the camera on"],
    ],
    also: ["camera"] },
  { id: "export", in: "done", q: K("The video is finished"),
    w: "export finish save render file mp4 done klaar opslaan exporteren bestand maken afmaken video opslaan duurt lang lengte wachten renderen downloaden kwaliteit scherp resolutie",
    s: K("Click Export. Clipper makes one video file of it, and you can watch it first."),
    a: K("Exporting makes one video file of everything on the timeline."),
    do: [
      [K("Click {Export} at the top right."), "#st-export"],
      [K("Choose {Best quality}. That is right for YouTube."), "#st-export > =Best quality", "next"],
      [K("Click {Export}. You can keep using your PC. Leave Clipper open."), "#st-export > #ex-go"],
      [K("Is it ready? Watch the video first."), "#st-ex-v", "ready"],
    ],
    tip: [K("Something wrong? Click {Change something}, fix it and export again.")],
    also: ["send", "youtube", "file", "noexport"] },
  { id: "send", in: "done", q: K("Send the finished video to a friend"),
    w: "send share friend send versturen sturen vriend delen doorsturen opsturen app whatsapp appen link groot",
    s: K("Click Export. When the video is ready, click your friend's name."),
    do: [
      [K("Click {Export} at the top right."), "#st-export"],
      [K("Click {Export} once more."), "#st-export > #ex-go"],
      [K("Wait until it says {Your video is ready}."), "", "ready"],
      [K("Click the name of your friend."), "#ex-friends button"],
    ],
    tip: [K("You can close the window. Leave Clipper running until the video has arrived.")],
    no: K("You only see friends who send you clips. For someone else: {Show the file}, and send it with Discord or WeTransfer."),
    also: ["notseen", "file"] },
  { id: "youtube", in: "done", q: K("Put the video on YouTube"),
    w: "youtube upload publish online channel youtube uploaden online kanaal plaatsen zetten",
    a: K("Clipper makes the file. You put it on YouTube yourself."),
    do: [
      [K("Click {Export} at the top right."), "#st-export"],
      [K("Choose {Best quality} and click {Export}."), "#st-export > #ex-go"],
      [K("Is it ready? Click {Show the file}."), "#ex-show"],
      [K("Go to YouTube, click the plus and drag the file into the window."), "", "next"],
    ],
    also: ["send", "file"] },
  { id: "file", in: "done", q: K("Where is my finished video?"),
    w: "file folder location find where bestand map vinden waar plek opgeslagen staat exporteren kwijt is gebleven export mijn",
    a: K("After exporting, click {Show the file}. The folder with your video opens."),
    also: ["export", "youtube"] },
  { id: "otherpc", in: "done", q: K("Take the project to another PC"),
    w: "project file backup copy pc laptop move pc bestand kopie bewaren back-up backup laptop overzetten meenemen andere computer",
    s: K("Click the three dots and Save as one file. On the other PC: Open a project file, under the months."),
    do: [
      [K("Click the three dots at the top."), "#st-more"],
      [K("Click {Save as one file} and choose a place. All clips are in it, so the file can be big."), "#st-more > =Save as one file", "next"],
      [K("Take the file to the other PC, for example on a USB stick."), "", "next"],
      [K("Open Clipper there and click {Open a project file}, under the months."), "", "next"],
    ],
    also: ["copy"] },
  { id: "check", in: "done", q: K("Check your video for mistakes"),
    w: "check mistakes forgot test review nakijken controleren fout foutjes vergeten zeker goed",
    has: ["Check the video"],
    do: [
      [K("Click {Export} at the top right."), "#st-export"],
      [K("Look at the list. Click a line to go to that spot."), "#tm-check", "next"],
    ],
    no: K("These are only tips. You can always export."),
    also: ["export"] },
  { id: "part", in: "done", q: K("Export only a piece"),
    w: "part range piece export short only stuk stukje deel exporteren opslaan alleen",
    has: ["Only the chosen piece"],
    do: [
      [K("Put the playhead at the start and press [I]."), "#st-ruler", "next"],
      [K("Put the playhead at the end and press [O]."), "#st-ruler", "next"],
      [K("Click {Export} and choose {Only the chosen piece}."), "#st-export > #tm-only", "next"],
    ],
    also: ["export"] },
  { id: "chapters", in: "done", q: K("Chapters for YouTube"),
    w: "chapters end stop einde stoppen youtube description marker flag mark hoofdstukken beschrijving youtube tijden vlaggetje markering",
    has: ["Start a chapter"],
    do: [
      [K("Put the playhead where a new part starts."), "#st-ruler", "moved"],
      [K("Click {Chapter} above the timeline, or press [M]."), "#tm-mark"],
      [K("Type a name. Do this for every part."), "", "next"],
      [K("Export the video, click {Copy the chapters} and paste them under your video on YouTube."), "", "next"],
    ],
    tip: [K("A chapter goes on until the next one. Should it stop earlier? Drag the end of its bar, or press [Shift+M] there."), K("[Shift+↑] and [Shift+↓] jump from chapter to chapter.")],
    no: K("YouTube wants at least three, of ten seconds or more."),
    also: ["youtube"] },
  { id: "gif", in: "done", q: K("Save a piece as a GIF"),
    w: "gif loop image picture gif plaatje bewegend stukje opslaan",
    has: ["Save as GIF"],
    do: [
      [K("Click {Export} and choose {Save as GIF}."), "#st-export > =Save as GIF", "next"],
    ],
    no: K("A GIF has no sound and lasts ten seconds at most."),
    also: ["export"] },
  { id: "dragout", in: "done", q: K("Drag your video into Discord"),
    w: "discord drag share friends send slepen delen discord sturen vrienden",
    has: ["Drag to Discord"],
    do: [
      [K("Export the video first."), "#st-export", "next"],
      [K("Drag the dots at {Drag to Discord} into Discord.")],
    ],
    no: K("Wait until it is ready. Then drag again."),
    also: ["send", "export"] },
  { id: "keep", in: "done", q: K("Keep a clip for the group"),
    w: "group keep storage space free friends groep bewaren ruimte schijf vol vrienden opslag",
    has: ["I'll keep it"],
    do: [
      [K("Click {I'll keep it} at the clip.")],
      [K("Then your friends can remove it on their pc.")],
    ],
    no: K("Clipper only removes a clip here when somebody else really has it."),
    also: ["send"] },
  { id: "nosound", in: "fix", q: K("I hear nothing"),
    w: "no sound silent audio mute hear geen geluid stil hoor niks niets hoor audio weg doet het niet geluid weg stem stemmen horen muted",
    look: "sound",
    ask: { q: K("When do you hear nothing?"), or: [
      [K("In every clip"), { a: K("Then it is your PC, not your video. Click the speaker of Windows at the bottom right. Is the sound on, and is the right headset or speaker chosen? In the volume mixer, Clipper must not be muted.") }],
      [K("In one clip"), { a: K("Is there no {Volume} on the right? Then this clip was recorded without sound. Put music under it."), do: [[K("Click the clip."), "@clip"], [K("Look at {Volume} on the right. Is it at 0%? Drag it to 100%."), "@clip > =Volume", "next"]] }],
      [K("I miss the voices"), { a: K("Click the clip and then {Volume per sound}. Is there no slider for Discord or your microphone? Then they weren't recorded. You can't add them afterwards.") }],
      [K("Only in the finished file"), { a: K("Play the file in another program. Do you hear nothing there either? Export it once more.") }],
    ] },
    also: ["loud", "apart"] },
  { id: "black", in: "fix", q: K("The picture is black"),
    w: "black screen empty no picture nothing zwart scherm leeg geen beeld zie niets donker",
    look: "black",
    ask: { q: K("Where is it black?"), or: [
      [K("Only at the start or end of a clip"), { a: K("That comes from a fade, or from the transition {Through black}."), do: [[K("Click the clip."), "@clip"], [K("Drag {In} and {Out} under {Fade} to the left."), "@clip > =Fade", "next"]] }],
      [K("A whole clip"), { a: K("Is the clip red on the timeline? Then its file is gone. Is it not red? Look at the clip in your library. If it is black there too, it was recorded that way.") }],
      [K("Next to or above the picture"), { a: K("Those are black bars: the clip has another shape than the video. Click the clip and choose {Fill the screen}.") }],
      [K("Everywhere"), { a: K("Go back to your months and open the video again. Is it still black? Close Clipper completely and start it again. Your work is saved.") }],
    ] },
    also: ["gone", "bars", "fade"] },
  { id: "choppy", in: "fix", q: K("The video stutters"),
    w: "lag stutter slow choppy freeze fps hapert haperen traag langzaam schokt stottert vastgelopen loopt vast hangt lagt smooth soepel speelt",
    ask: { q: K("Where does it stutter?"), or: [
      [K("Only here in the editor"), { a: K("Your finished video will be fine: Clipper makes it picture by picture. To make the editor faster, close your game and your browser. Wait until an export is done.") }],
      [K("Also in the clip in my library"), { a: K("Then it was recorded that way. Your PC was too busy at that moment. Choose a lower quality in {Settings} for new clips.") }],
      [K("In the finished file"), { a: K("Try another program to play it. Is it still not smooth? Export it with {Smaller file}: that plays more easily.") }],
    ] },
    also: ["play", "export"] },
  { id: "gone", in: "fix", q: K("A clip is red or its file is gone"),
    w: "red missing file gone deleted moved rood ontbreekt weg bestand verdwenen verplaatst verwijderd niet gevonden kwijt alles",
    a: K("A red clip has lost its file. It was deleted, moved or renamed, or it is on a drive that isn't connected."),
    look: "gone",
    do: [
      [K("Look in the recycle bin of Windows and put the file back.")],
      [K("Is it on an external drive? Connect it.")],
      [K("Was it a friend's clip? Ask them to send it again.")],
      [K("Close the video and open it again. The red is gone when the file is found.")],
    ],
    also: ["remove", "otherpc"] },
  { id: "noexport", in: "fix", q: K("Exporting does not work"),
    w: "export fails error stuck grey exporteren mislukt fout lukt niet werkt niet vast grijs blijft hangen opslaan",
    look: "export",
    ask: { q: K("What happens?"), or: [
      [K("The button is grey"), { a: K("There is nothing on the timeline yet. Click {Clips} on the left and then a clip.") }],
      [K("It says there is not enough room"), { a: K("Empty the recycle bin or delete old clips. Then try again.") }],
      [K("A video is being made already"), { a: K("Clipper makes one video at a time. Wait until the other one is done.") }],
      [K("Another message"), { a: K("Close your game and other heavy programs and export again. Does it stop at the same place? Take out the clip that is there and try once more. {Report a problem} in Settings tells the maker what happened.") }],
    ] },
    also: ["export", "gone"] },
  { id: "notseen", in: "fix", q: K("My friend doesn't see the video"),
    w: "friend send arrive receive not seen vriend ziet krijgt ontvangt niet aangekomen onderweg versturen offline uit",
    a: K("Under your months you see where the video is."),
    look: "out",
    ask: { q: K("What does it say there?"), or: [
      [K("On its way"), { a: K("Leave Clipper running, and let your friend open Clipper too. The video goes when both PCs are on.") }],
      [K("The friend's PC is off"), { a: K("It goes by itself as soon as your friend starts Clipper. You don't have to do anything.") }],
      [K("The friend has to connect again"), { a: K("Your friend fills in your code once more in Settings. You allow it here.") }],
      [K("It has arrived"), { a: K("Your friend sees the video above their own clips. Is editor mode on there? Then it isn't shown: turn it off for a moment.") }],
      [K("Nothing"), { a: K("Then it wasn't sent. Export the video and click the name of your friend.") }],
    ] },
    also: ["send", "file"] },
  { id: "textgone", in: "fix", q: K("I don't see my text or photo"),
    w: "text photo invisible gone missing tekst foto onzichtbaar weg niet te zien verdwenen",
    do: [
      [K("Click the text or photo on the timeline."), "@over", "sel"],
      [K("Is the playhead on it? You only see it there."), "@sel", "next"],
      [K("Choose the middle box under {Place}. It may have been outside the picture."), "=Place", "next"],
    ],
    also: ["place", "photolong"] },
  { id: "grey", in: "fix", q: K("A button is grey"),
    w: "button grey disabled click nothing happens knop grijs doet niets klikken werkt niet kan niet",
    a: K("A grey button has nothing to work on yet. Most of the time you first have to click a clip."),
    do: [
      [K("{Split}: put the playhead in the middle of a clip.")],
      [K("{Duplicate} and the bin: click a clip first.")],
      [K("{In order}: everything is in order already.")],
      [K("{Export}: put a clip on the timeline first.")],
    ],
    also: ["split", "put"] },
  { id: "setgone", in: "fix", q: K("Where are the settings of my clip?"),
    w: "settings panel right gone where volume speed instellingen rechts paneel weg waar vind ik volume snelheid zoeken",
    a: K("You see them when one clip, text or sound is selected."),
    do: [
      [K("Click the clip on the timeline."), "@clip"],
      [K("In a big window they are on the right. In a small window they take the place of the panel on the left."), "#st-right", "next"],
    ],
    also: ["loud", "speed"] },
  { id: "orange", in: "fix", q: K("A clip has an orange edge"),
    w: "orange edge new color oranje rand nieuw kleur betekent",
    a: K("That is a new clip. A friend sent it after you started, and Clipper put it in its place. Click it and the edge goes away."),
    also: ["remove", "order"] },
];
// With what is selected (hpNow): the title above the list, and the topics.
const HP_FOR = {
  empty: [K("A good start"), ["put", "photopiece", "camera", "music"]],
  none: [K("Often asked"), ["cut", "text", "music", "export"]],
  clip: [K("You clicked a clip"), ["short", "cut", "zoom", "loud", "speed", "bars", "fade", "move", "size", "apart", "remove", "look", "slowhere", "equal", "soundline", "loosen", "clipoff", "pastelook", "swap", "slip", "mirror", "backwards"]],
  text: [K("You clicked a text"), ["textlook", "font", "place", "photolong", "textgone", "moving"]],
  photo: [K("You clicked a photo"), ["place", "photolong", "see", "photopiece", "crop", "moving"]],
  video: [K("You clicked a video over your clips"), ["place", "camplace", "photopiece", "loud", "see", "crop", "moving"]],
  sound: [K("You clicked music or a sound"), ["musicvol", "musicend", "soundfade", "musicpart", "musicfit", "duck", "soundline"]],
  camera: [K("You clicked the camera"), ["camplace", "camoff", "place", "crop", "moving"]],
  cut: [K("You clicked a transition"), ["trans", "translen", "transall", "transoff", "transdir", "transkey", "transblock"]],
  many: [K("You selected several things"), ["many", "loud", "move", "remove", "pastelook", "equal"]],
  gone: [K("The file of this clip is gone"), ["gone", "remove"]],
};
// Nothing selected: the group that goes with the tab that is open.
const HP_TABS = {clips: "start", text: "text", photos: "view", sound: "sound", trans: "fx", camera: "cam", fx: "fx"};
// The question marks: heading of a block on the right → topic.
const HP_MARKS = {
  Zoom: "zoom",
  Sound: "loud",
  Speed: "speed",
  Fade: "fade",
  Picture: "bars",
  Place: "place",
  Look: "textlook",
  Font: "font",
  "Next to the clip": "camplace",
  Transition: "trans",
  "More: size, place, crop": "size",
  Effects: "look",
  "All clips equally loud": "equal",
  "Volume per kind": "kinds",
  Hide: "hide",
  "Censored spot": "hide",
  "Freeze frame": "freeze",
  "This moment": "slowhere",
  "Music softer while you talk": "duck",
};
// Why a button is grey (Show me says it).
const HP_GREY = {
  "st-split": K("This button is grey. Put the playhead in the middle of a clip first."),
  "st-del": K("This button is grey. Click a clip first."),
  "st-copy": K("This button is grey. Click a clip first."),
  "st-sort": K("This button is grey: everything is in order already."),
  "st-undo": K("This button is grey: there is nothing to take back yet."),
  "st-export": K("This button is grey. Put a clip on the timeline first."),
};
const HP_TOUR = {
  full: [
    [K("This is your video. Click the play button to watch it."), "#st-play", "play"],
    [K("This is the timeline: your clips from left to right. Click a clip."), "@clip", "sel"],
    [K("Here you change the clip you clicked, such as the sound and the speed."), "#st-right", "next"],
    [K("Here you add things: text, photos, music and transitions."), "#st-tabs", "next"],
    [K("Ready? {Export} makes one video of it. Stuck? Press [F1] for Help."), "#st-export", "next"],
  ],
  empty: [
    [K("Your clips are here. Click one to put it on the timeline."), "tab:clips > @new", "put"],
    [K("This is the timeline: your clips from left to right."), "#st-tl", "next"],
    [K("Here you change the clip you clicked, such as the sound and the speed."), "#st-right", "next"],
    [K("Ready? {Export} makes one video of it. Stuck? Press [F1] for Help."), "#st-export", "next"],
  ],
};
// A group: [title, rows, picture]. A row: [what it does, its keys ("|" = or, otherwise together), only there when the app has this text]
const HP_KEYS = [
  [K("Watch"), [
    [K("Play or stop"), ["Space"]],
    [K("One frame back or on"), ["←", "|", "→"]],
    [K("One second back or on"), ["Shift", "←", "|", "→"]],
    [K("To the start or the end"), ["Home", "|", "End"]],
    [K("Play back, stop, play on"), ["J", "|", "K", "|", "L"], "Play around the playhead"],
    [K("From cut to cut"), ["↑", "|", "↓"], "Play around the playhead"],
    [K("See the cut here again"), ["/"], "Play around the playhead"],
    [K("From flag to flag"), ["Shift", "↑", "|", "↓"], "Put a marker"],
  ], "<path fill=\"currentColor\" d=\"M8 5.8v12.4L18.3 12z\"/>"],
  [K("Cut things"), [
    [K("Split at the playhead"), ["S"]],
    [K("Also split"), ["Ctrl", "B"]],
    [K("Cut off everything before the playhead"), ["Q"]],
    [K("Cut off everything after the playhead"), ["W"]],
    [K("Take out what is selected"), ["Del"]],
    [K("Begin and end of a piece"), ["I", "|", "O"], "Throw the chosen piece away"],
    [K("Another moment of the clip"), ["Alt", "drag"], "Choose another moment"],
    [K("Your own transition here"), ["T"], "Put it under the T key"],
  ], "<circle cx=\"6\" cy=\"6.5\" r=\"2.8\"/><circle cx=\"6\" cy=\"17.5\" r=\"2.8\"/><path d=\"M8.3 8.2 20 18M8.3 15.8 20 6\"/>"],
  [K("Select and copy"), [
    [K("Choose one more"), ["Ctrl", "click"]],
    [K("Choose all clips"), ["Ctrl", "A"]],
    [K("Copy, cut or paste"), ["Ctrl", "C", "|", "X", "|", "V"]],
    [K("Nothing selected, close a menu"), ["Esc"]],
    [K("Give the settings to other clips"), ["Alt", "V"], "Give settings to other clips"],
    [K("Clip off or on"), ["D"], "Switch off, but keep it"],
  ], "<rect x=\"8.5\" y=\"8.5\" width=\"11\" height=\"11\" rx=\"2\"/><path d=\"M15.5 5.5v-1h-11v11h1\"/>"],
  [K("Go back"), [
    [K("Take back a change"), ["Ctrl", "Z"]],
    [K("Do it again"), ["Ctrl", "Y"]],
  ], "<path d=\"M9 5 4.5 9.5 9 14M5 9.5h9a5 5 0 0 1 0 10h-3\"/>"],
  [K("The timeline"), [
    [K("See it bigger or smaller"), ["+", "|", "−"]],
    [K("The same with the mouse"), ["Ctrl", "wheel"]],
    [K("Help"), ["F1"]],
    [K("Everything, and back again"), ["0"], "Everything in view / back"],
    [K("The magnet on or off"), ["N"], "Magnet on / off"],
    [K("Begin a chapter"), ["M"], "Start a chapter"],
    [K("End a chapter here"), ["Shift+M"], "End the chapter"],
  ], "<path d=\"M4 7h16M4 12h10M4 17h13\"/>"],
];

// ---------- texts ----------
const hp = { path: [], q: "", tree: {} };
const hpTopic = (id) => HP_TOPICS.find((t) => t.id === id);
const hpEl = (tag, cls, ...kids) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...kids.filter((k) => k != null && k !== false)); return e; };
const hpBtn = (cls, click, ...kids) => { const b = hpEl("button", cls, ...kids); b.type = "button"; b.onclick = click; return b; };
// "Click {Split} or press [S]." → text, the button's own name in bold, and a key.
function hpText(en, el = document.createElement("span")) {
  for (const p of T(en).split(/(\{[^{}]+\}|\[[^[\]]+\])/)) {
    if (p[0] === "{") el.append(hpEl("b", "hp-name", T(p.slice(1, -1))));
    else if (p[0] === "[") el.append(hpEl("kbd", "", p.slice(1, -1)));
    else if (p) el.append(p);
  }
  return el;
}
const hpPlain = (en) => T(en).replace(/\{([^{}]+)\}/g, (_, k) => T(k)).replace(/[[\]]/g, "");

// Is the feature there? nl.json holds exactly the texts the app uses (a test sees to that), so
// a button that isn't in it doesn't exist, and what mentions it stays hidden.
const hpNames = (...v) => v.flat(9).filter((x) => typeof x === "string").flatMap((s) => [...s.matchAll(/\{([^{}]+)\}|(?:^|> )=([^>]+)/g)].map((m) => (m[1] || m[2]).trim()));
const hpThere = (...v) => { const nl = window.CLIPPER_I18N?.nl || {}; return hpNames(v).every((k) => k in nl); };
const hpIn = (en) => en in (window.CLIPPER_I18N?.nl || {});   // does the app have this text?
const hpHas = (t) => (t.ok ??= (!t.has || t.has.every((x) => (/^[#.]/.test(x) ? !!document.querySelector(x) : hpIn(x)))) && hpThere(t.q, t.a || "", t.s || "", t.do || [])) && (t.in !== "fix" || HP.fix);
const hpAll = () => HP_TOPICS.filter(hpHas);

// ---------- searching ----------
// Words are compared without accents and word endings, and with a typing mistake in them.
const hpFold = (s) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[’']s\b/g, "s").replace(/[^a-z0-9+?]+/g, " ").trim();
const hpStem = (w) => (w.length < 5 ? w : w.replace(/(ingen|ing|en|er|es|je|ed|t|s|e)$/, "").replace(/([bdfgklmnprst])\1$/, "$1").replace(/(aa|ee|oo|uu)(?=[b-df-hj-np-tv-z]$)/, (m) => m[0]));
const hpWords = (s) => { const v = hpFold(s).split(" ").filter(Boolean), u = v.filter((w) => !HP_SKIP.has(w)); return u.length ? u : v; };
// How many letters are wrong, up to `max` (two swapped letters count as one).
function hpOff(a, b, max) {
  if (Math.abs(a.length - b.length) > max) return 9;
  let p2 = [], p = [...Array(b.length + 1).keys()];
  for (let i = 1; i <= a.length; i++) {
    const r = [i];
    for (let j = 1; j <= b.length; j++) {
      r[j] = Math.min(p[j] + 1, r[j - 1] + 1, p[j - 1] + (a[i - 1] !== b[j - 1]));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) r[j] = Math.min(r[j], p2[j - 2] + 1);
    }
    p2 = p; p = r;
  }
  return p[b.length];
}
function hpSame(q, w, last = true) {   // 0…1: how much word `w` looks like what was typed; the last word may be half typed
  if (q === w) return 1;
  const a = hpStem(q), b = hpStem(w);
  if (a === b) return .95;
  if (q.length >= 3 && w.startsWith(q)) return last ? .8 : .5;
  if (a.length >= 4 && (w.includes(a) || (b.length >= 4 && q.includes(b)))) return .65;
  const max = q.length < 4 ? 0 : q.length < 8 ? 1 : 2, n = max ? hpOff(q, w, max) : 9;
  return n <= max ? .92 - .14 * n : 0;
}
let hpIndex = null;
function hpFind(text) {
  const all = hpAll(), lang = I18N.lang();
  const bag = (n, ...v) => [n, [...new Set(v.flat().filter(Boolean).map(hpPlain).flatMap((s) => hpFold(s).split(" ").filter(Boolean)))]];
  if (hpIndex?.lang !== lang) hpIndex = { lang, rows: all.map((t) => ({ t, w: [bag(3, t.q), [2.7, hpWords(t.q + " " + (window.CLIPPER_I18N?.nl[t.q] || ""))], bag(2.4, t.w), bag(1, t.a, t.s, (t.do || []).map((d) => d[0]), t.no)] })) };
  const typed = hpWords(text);
  if (!typed.length) return [];
  const best = typed.map((q, i) => hpIndex.rows.map((r) => Math.max(...r.w.map(([n, v]) => n * v.reduce((m, w) => Math.max(m, hpSame(q, w, i === typed.length - 1)), 0)))));
  // A word that few topics have says more than one they all have.
  const rare = best.map((v) => Math.log(1 + v.length / (1 + v.filter((x) => x > .9).length)));
  // And a title that says just what was typed wins from a longer one.
  const title = hpIndex.rows.map(({ w: [[, v]] }) => v.filter((w) => typed.some((q) => hpSame(q, w) > .6)).length / (v.filter((w) => !HP_SKIP.has(w)).length || 1));
  const score = hpIndex.rows.map((r, k) => ({ t: r.t, n: (1 + .35 * title[k]) * best.reduce((s, v, i) => s + v[k] * rare[i], 0) * (.4 + .6 * best.filter((v) => v[k] > .5).length / typed.length) }));
  const v = score.filter((x) => x.n > .8).sort((a, b) => b.n - a.n);
  return v.filter((x) => x.n > v[0].n * .38).slice(0, 7).map((x) => x.t);
}

// ---------- what is selected ----------
function hpNow() {
  if (!st.doc) return "";
  if (!st.doc.items.length && !st.doc.layers.length) return "empty";
  if (st.cut) return "cut";
  if (st.sel.size > 1) return "many";
  const i = only(), m = i && stMedia(i);
  if (!i) return "none";
  if (!m) return "text";
  if (m.gone) return "gone";
  if (isSound(i)) return "sound";
  if (m.cam || m.camera_of) return inMain(i.id) ? "clip" : "camera";
  return inMain(i.id) ? "clip" : m.kind === "image" ? "photo" : "video";
}

// ---------- the panel ----------
const hpIco = (k) => { const s = hpEl("span", "hp-ico"); s.innerHTML = ico(k); return s; };
const hpChev = '<svg class="ico hp-chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 5 7 7-7 7"/></svg>';
function hpRow(text, click, { icon, sub, cls = "" } = {}) {
  const t = hpEl("span", "hp-t", text), b = hpBtn("hp-row " + cls, click, icon && hpIco(icon), t);
  if (sub) t.append(hpEl("small", "", sub));
  b.insertAdjacentHTML("beforeend", hpChev);
  return b;
}
const hpLink = (t, sub) => hpRow(hpPlain(t.q), () => hpGo("t:" + t.id), { sub: sub && hpPlain(t.s || t.a || "") });
const hpList = (...rows) => hpEl("div", "hp-list", ...rows);
const hpHead = (t) => hpEl("h3", "", t);
function helpPanel() {
  const box = hpEl("div", "hp");
  hpDraw(box);
  return [box];
}
function hpGo(page, dir = 1) {
  if (dir > 0) hp.path.push(page); else hp.path.pop();
  const p = $("st-panel"), box = p.querySelector(".hp");
  if (!box) return;
  hpDraw(box); p.scrollTop = 0; slideIn(box, dir);
  (box.querySelector(".hp-back") || box.querySelector("input"))?.focus({ preventScroll: true });
}
function hpDraw(box = document.querySelector("#st-panel .hp")) {
  if (!box) return;
  const at = hp.path.at(-1) || "", [kind, id] = [at.slice(0, 1), at.slice(2)];
  const up = hp.path.at(-2) || "", name = !up ? (hp.q ? T("Search results") : T("Help")) : up[0] === "g" ? T(HP_GROUPS.find((g) => g[0] === up.slice(2))[1]) : up[0] === "k" ? T("All keys") : hpPlain(hpTopic(up.slice(2)).q);
  const back = () => { const b = hpBtn("hp-back", () => hpGo("", -1), hpEl("span", "", name)); b.insertAdjacentHTML("afterbegin", '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg>'); b.title = T("Back"); return b; };
  if (!at) box.replaceChildren(...hpHome());
  else if (kind === "g") { const g = HP_GROUPS.find((x) => x[0] === id); box.replaceChildren(back(), hpEl("h2", "", T(g[1])), hpList(...hpAll().filter((t) => t.in === id).map((t) => hpLink(t)))); }
  else if (kind === "k") box.replaceChildren(back(), hpEl("h2", "", T("All keys")), ...hpKeys());
  else box.replaceChildren(back(), ...hpPage(hpTopic(id)));
}
function hpHome() {
  const find = hpEl("input", ""), body = hpEl("div", "hp-body");
  find.type = "text"; find.value = hp.q; find.placeholder = T("What do you want to do?"); find.autocomplete = "off"; find.spellcheck = false; find.setAttribute("aria-label", find.placeholder);
  const draw = () => {
    hp.q = find.value.trim();
    if (!hp.q) return body.replaceChildren(...hpStart());
    const v = hpFind(hp.q);
    body.replaceChildren(...(v.length ? [hpList(...v.map((t) => hpLink(t, true)))] : [hint(T("Nothing found. Try another word, such as text or music.")), ...hpGroups()]));
  };
  find.oninput = draw;
  find.onkeydown = (e) => { const b = body.querySelector(".hp-row"); if (e.key === "Enter" && hp.q) b?.click(); if (e.key === "ArrowDown" && b) { e.preventDefault(); b.focus(); } };
  draw();
  return [find, body];
}
function hpGroups() {
  const rows = HP_GROUPS.filter(([id]) => hpAll().some((t) => t.in === id)).map(([id, name, icon]) => hpRow(T(name), () => hpGo("g:" + id), { icon }));
  if (HP.keys) rows.push(hpRow(T("All keys"), () => hpGo("k:"), { icon: "keys" }));
  if (HP.tour && HP.coach) rows.push(hpRow(T("A short tour"), hpTour, { icon: "tour" }));
  const g = hpEl("div", "hp-tiles", ...rows);
  for (const r of rows) { r.className = "hp-tile"; r.querySelector(".hp-chev")?.remove(); }
  return [g];
}
function hpStart() {
  const v = hpGroups(), now = hpNow(), tab = now === "none" && hp.from !== "clips" && HP_TABS[hp.from], f = HP_FOR[now];
  // Nothing selected: what goes with the tab somebody came from.
  const list = tab ? hpAll().filter((t) => t.in === tab) : (f?.[1] || []).map(hpTopic).filter((t) => t && hpHas(t));
  if (HP.marks && list.length) {
    const more = list.slice(4), box = hpList(...list.slice(0, 4).map((t) => hpLink(t)));
    if (more.length) box.append(hpBtn("hp-more", (e) => e.currentTarget.replaceWith(...more.map((t) => hpLink(t))), T("Show more")));
    v.unshift(hpEl("section", "hp-now", hpHead(tab ? T(HP_GROUPS.find((g) => g[0] === tab)[1]) : T(f[0])), box));
  }
  return v;
}
function hpPage(t) {
  const v = [hpEl("h2", "", hpText(t.q))];
  if (t.a) v.push(hpText(t.a, hpEl("p", "hp-a")));
  if (t.in === "fix") v.push(...hpFix(t));
  if (t.pic) v.push(hpPic(t.pic));
  if (t.do) v.push(...hpSteps(t.do, t));
  if (t.keys) { const p = hpEl("p", "hp-fast", T("Faster:"), " "); t.keys.forEach((k, n) => p.append(...(n ? [" / "] : []), hpEl("kbd", "", hpKeyName(k)))); v.push(p); }
  const tips = (t.tip || []).filter((x) => hpThere(x));
  if (tips.length) v.push(hpEl("ul", "hp-tips", ...tips.map((x) => hpText(x, hpEl("li")))));
  if (t.no && hpThere(t.no)) { const d = hpEl("details", "st-more hp-no", hpEl("summary", "", T("Doesn't it work?")), hpText(t.no, hpEl("p"))); v.push(d); }
  const also = (t.also || []).map(hpTopic).filter((x) => x && hpHas(x));
  if (also.length) v.push(hpEl("section", "", hpHead(T("Goes with this")), hpList(...also.map((x) => hpLink(x)))));
  return v;
}
function hpSteps(steps, t) {
  const v = [];
  if (HP.coach && steps.some((s) => s[1])) v.push(hpBtn("primary wide hp-show", () => hpCoach(steps, t), T("Show me")));
  v.push(hpEl("ol", "hp-do", ...steps.map((s) => hpText(s[0], hpEl("li")))));
  return v;
}
// A small moving picture: four or five coloured blocks, moved by help.css.
const hpPic = (k) => { const e = hpEl("div", "hp-pic hp-" + k + (motionOk() ? " go" : ""), ...Array.from({ length: 6 }, () => document.createElement("i"))); e.setAttribute("aria-hidden", "true"); return e; };

// ---------- something is wrong ----------
// First what Clipper sees itself in this video, then questions with one answer each.
function hpFix(t) {
  const v = [], seen = t.look ? HP_LOOK[t.look]() : [];
  for (const f of seen.slice(0, 3)) {
    const c = hpEl("div", "hp-found", hpEl("p", "", f.text));
    if (HP.coach && (f.id || f.at)) c.append(hpBtn("small", () => { if (f.id) { select(f.id); stSeek(f.t); tlShow(f.t); } hpCoach([[f.how, f.at || "@sel", "next"]], t); }, T("Show me")));
    v.push(c);
  }
  if (t.look && !seen.length) v.push(hpEl("p", "hp-fine", T("Clipper looked at your video and sees nothing strange here.")));
  if (t.ask) v.push(hpAsk(t.ask, t, t.id));
  return v;
}
function hpAsk(node, t, key) {
  const box = hpEl("div", "hp-ask"), out = hpEl("div", "hp-answer"), pick = hp.tree[key];
  const show = (k) => {
    hp.tree[key] = k;
    [...list.children].forEach((b, n) => { b.classList.toggle("on", n === k); b.setAttribute("aria-pressed", String(n === k)); });
    const a = node.or[k][1];
    out.replaceChildren(...(a.or ? [hpAsk(a, t, key + "." + k)] : [...(a.do ? hpSteps(a.do, t) : []), a.a && hpText(a.a, hpEl("p"))].filter(Boolean)));
  };
  const list = hpEl("div", "hp-pick", ...node.or.map(([text], k) => hpBtn("", () => show(k), T(text))));
  box.append(hpHead(T(node.q)), list, out);
  if (pick != null) show(pick);
  return box;
}
const hpAt = (i) => { const k = st.doc.items.indexOf(i); return k < 0 ? i.at : starts()[k]; };
const hpFound = (i, text, how, at) => ({ id: i.id, t: Math.min(total() - 1, hpAt(i) + Math.min(30, Math.floor(i.len / 2))), text, how, at });
const hpUnder = () => { const t = Math.floor(st.t), m = itemAt(t); return [m?.i, ...st.doc.layers.filter((l) => t >= l.at && t < l.at + l.len)].filter(Boolean); };
const HP_LOOK = {
  sound() {
    const here = new Set(hpUnder()), all = [...st.doc.items, ...st.doc.layers].filter((i) => stMedia(i)?.tracks?.length).sort((a, b) => here.has(b) - here.has(a));
    const v = all.filter((i) => val(i, "vol") === 0).map((i) => hpFound(i, TF("The volume of “{name}” is at 0%.", { name: tlLabel(i) }), K("Drag {Volume} to the right."), "@sel > =Volume"));
    for (const i of all) if (i.tv && Object.values(i.tv).some((x) => x === 0)) v.push(hpFound(i, TF("In “{name}” one of the sounds is at 0%.", { name: tlLabel(i) }), K("Drag the slider that is at 0% to the right."), "@sel > =Back to one volume"));
    const m = itemAt(Math.floor(st.t))?.i;
    if (m && stMedia(m) && !stMedia(m).gone && stMedia(m).kind === "video" && !stMedia(m).tracks?.length) v.push(hpFound(m, TF("“{name}” was recorded without sound.", { name: tlLabel(m) }), K("This clip has no sound of its own. You can put music under it."), "@sel"));
    return v;
  },
  black() {
    const v = HP_LOOK.gone(), t = Math.floor(st.t), m = itemAt(t);
    if (!m) return v;
    const n = t - m.at, k = st.doc.items[m.k + 1], near = (i, d) => i?.trans?.kind === "black" && Math.abs(d) <= i.trans.len;
    if (n < val(m.i, "fin") || m.i.len - n < val(m.i, "fout")) v.push(hpFound(m.i, T("The playhead is in a piece that fades. That is black at the start or the end."), K("Drag {In} and {Out} under {Fade} to the left to take the fade off."), "@sel > =Fade"));
    if (near(m.i, n) || near(k, m.i.len - n)) v.push({ text: T("The playhead is close to the transition Through black."), at: "@cut", how: K("Click the round button between the two clips and pick another one on the left.") });
    return v;
  },
  gone: () => [...st.doc.items, ...st.doc.layers].filter((i) => stMedia(i)?.gone).map((i) => hpFound(i, TF("The file of “{name}” can't be found.", { name: tlLabel(i) || stMedia(i).path.split(/[\\/]/).pop() }), K("This piece is red. Put the file back, or press [Delete] to take the piece out."), "@sel")),
  out: () => { const i = vids.out.items.at(-1); return i ? [{ text: `${vidName(i.path)}: ${vidLine(i)}` }] : []; },
  export: () => [...(total() ? [] : [{ text: T("There is nothing on the timeline yet"), at: "tab:clips > .st-clip", how: K("Click a clip to put it on the timeline.") }]), ...HP_LOOK.gone()],
};

// ---------- all keys ----------
const hpKeyName = (k) => ({ Space: T("Space", "key"), click: T("click", "key"), wheel: T("wheel", "key"), drag: T("drag", "key") })[k] || k;
const HP_ARROW = { "←": "M19 12H5M11 6l-6 6 6 6", "→": "M5 12h14M13 6l6 6-6 6", "↑": "M12 19V5M6 11l6-6 6 6", "↓": "M12 5v14M6 13l6 6 6-6" };
// The same look as keyTable in keys.js, for a Clipper without that file.
const hpKeyHead = (pic, title) => { const h = hpEl("h3", "", title); if (pic) h.insertAdjacentHTML("afterbegin", `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${pic}</svg>`); return h; };
const hpTable = (groups) => groups.map(([title, rows, pic]) => hpEl("section", "keys hp-k", hpKeyHead(pic, T(title)), hpEl("dl", "", ...rows.map(([text, ...keys]) => {
  const dd = hpEl("dd");
  keys.forEach((k, n) => {
    if (k === "|" || (n && keys[n - 1] !== "|")) dd.append(hpEl("i", "", k === "|" ? "/" : "+"));
    if (k === "|") return;
    const cap = hpEl("kbd", "", HP_ARROW[k] ? "" : k);
    if (HP_ARROW[k]) { cap.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="${HP_ARROW[k]}"/></svg>`; cap.setAttribute("aria-label", k); }
    dd.append(cap);
  });
  return hpEl("div", "", hpEl("dt", "", T(text)), dd);
}))));
function hpKeys() {
  const find = hpEl("input"), out = hpEl("div", "hp-keys"), table = typeof keyTable === "function" ? keyTable : hpTable;
  find.type = "text"; find.placeholder = T("Search a key"); find.setAttribute("aria-label", find.placeholder);
  const draw = () => {
    const q = hpWords(find.value), raw = find.value.trim().toLowerCase();
    const fits = ([text, keys, has]) => (!has || hpIn(has)) && (!raw || keys.some((k) => hpKeyName(k).toLowerCase() === raw) || (q.length && q.every((x) => hpWords(hpPlain(text)).some((w) => hpSame(x, w) > .6))));
    const v = HP_KEYS.map(([name, rows, pic]) => [name, rows.filter(fits).map(([text, keys]) => [text, ...keys.map(hpKeyName)]), pic]).filter(([, rows]) => rows.length);
    out.replaceChildren(...(v.length ? table(v) : [hint(T("No key found. Try another word."))]));
  };
  find.oninput = draw; draw();
  return [find, out];
}

// ---------- show me ----------
// Points at the real button, waits until it is done, and goes on to the next step. A place is a
// chain: "tab:text > .st-preset" is the last one that can be seen, so somebody who is not there
// yet is first sent to the tab. "=Volume" is the control with that name, "@clip" see HP_PLACES.
let hpC = null, hpDown = false;
const HP_PACE = { look: 120, tick: 450 };   // ms
const hpSeen = (e) => !!e && (e.checkVisibility ? e.checkVisibility() : e.offsetParent !== null) && e.getBoundingClientRect().width > 0 && !e.closest(".closing, .leaving") && ($("st-ex").classList.contains("hidden") || $("st-ex").contains(e));
function hpNamed(en) {
  const s = T(en);
  for (const e of document.querySelectorAll(".share-menu .share-opt b, #st-ex :is(button, .st-choice b), #view-studio :is(button, summary, h3, .st-row > span)")) {
    const own = e.querySelector(".hp-w")?.textContent ?? (e.firstChild?.nodeType === 3 ? e.firstChild.data : e.textContent);
    const shut = own.trim() === s && hpC && e.closest(".st-fold.shut"); if (shut) foldPut(shut, true);   // the tour opens the group it is in
    if (own.trim() === s && hpSeen(e)) return e.closest(".share-opt, .st-choice") || (e.tagName === "H3" || e.tagName === "SPAN" ? e.parentElement : e);
  }
  return null;
}
const hpIsCam = (i) => !!i && !inMain(i.id) && !!(stMedia(i)?.cam || stMedia(i)?.camera_of);
const hpClipEl = (test) => { const m = itemAt(Math.floor(st.t)), v = [m?.i, ...st.doc.items, ...st.doc.layers].filter((i) => i && test(i)); return tlEls.get(v[0]?.id); };
const HP_PLACES = {
  sel: () => tlEls.get([...st.sel][0]),
  clip: () => (only() && inMain(only().id) ? HP_PLACES.sel() : hpClipEl((i) => inMain(i.id))),
  text: () => (only() && !only().m ? HP_PLACES.sel() : hpClipEl((i) => !i.m)),
  sound: () => (only() && isSound(only()) ? HP_PLACES.sel() : hpClipEl(isSound)),
  over: () => (only() && !inMain(only().id) && !isSound(only()) ? HP_PLACES.sel() : hpClipEl((i) => i.m && !inMain(i.id) && !isSound(i))),
  cam: () => (hpIsCam(only()) ? HP_PLACES.sel() : hpClipEl(hpIsCam)),
  cut: () => { const v = [...document.querySelectorAll(".tl-cut")].filter(hpSeen), x = tlX(st.t); return v.sort((a, b) => Math.abs(parseFloat(a.style.left) - x) - Math.abs(parseFloat(b.style.left) - x))[0]; },
  new: () => document.querySelector("#st-panel .st-clip:not(.used)") || document.querySelector("#st-panel .st-clip"),
  before: () => tlEls.get(itemAt(Math.floor(st.t) - 1)?.i.id),
  edge: () => HP_PLACES.sel()?.querySelector(".h-r"),
  zoom: () => document.querySelector(".tl-zoom"),
  box: () => ($("st-pick").classList.contains("on") ? $("st-pick") : null),
};
const hpGet = (p) => (p[0] === "=" ? hpNamed(p.slice(1)) : p[0] === "@" ? HP_PLACES[p.slice(1)]() : [...document.querySelectorAll(p.startsWith("tab:") ? `[data-tab="${p.slice(4)}"]` : p)].find(hpSeen));
function hpPlace(chain) {
  const v = chain.split(" > ");
  for (let k = v.length - 1; k >= 0; k--) {
    if (k < v.length - 1 && hpAtPlace(v[k])) continue;   // somebody is there already; the next thing just isn't there
    const e = hpGet(v[k]); if (hpSeen(e)) return { e, last: k === v.length - 1, name: v[k] };
  }
  return { e: null, last: false };
}
// Everything in the video, so also what a later version keeps next to the clips.
const hpDoc = () => JSON.stringify({ ...st.doc, media: 0 });
const hpSnap = () => ({ t: st.t, n: st.doc.items.length + st.doc.layers.length, doc: hpDoc(), name: st.doc.name, sel: only()?.id });
const hpMenu = () => document.querySelector(".share-menu:not(.closing)");
const HP_DONE = {
  next: () => false,
  menu: () => !!hpMenu(),
  moved: (a) => Math.abs(st.t - a.t) > 3 && !st.playing,
  edit: (a) => hpDoc() !== a.doc,
  more: (a) => st.doc.items.length + st.doc.layers.length > a.n,
  put: (a) => HP_DONE.more(a) || !!only(),   // a clip that is in the video already is only shown
  ready: () => hpSeen($("ex-show")),
  less: (a) => st.doc.items.length + st.doc.layers.length < a.n,
  play: () => st.playing,
  many: () => st.sel.size > 1,
  sel: () => !!st.sel.size,
  sel1: (a) => !!only() && only().id !== a.sel,
  zoomed: () => st.zoom != null,
  name: (a) => st.doc.name !== a.name,
};
// Without a word for it, a step is done by clicking the place, choosing that tab or selecting that thing.
function hpIsDone(c, s) {
  if (s[2]) return HP_DONE[s[2]](c.was);
  if (!s[1]) return false;
  return hpAtPlace(s[1].split(" > ").at(-1)) || c.hit;
}
function hpAtPlace(p) {
  const i = only();
  if (p.startsWith("tab:")) return st.tab === p.slice(4) && hpSeen($("st-panel"));   // the settings may lie over it
  if (p === "@clip") return !!i && inMain(i.id);
  if (p === "@text") return !!i && !i.m;
  if (p === "@sound") return !!i && isSound(i);
  if (p === "@over") return !!i && !!i.m && !inMain(i.id) && !isSound(i);
  if (p === "@cam") return hpIsCam(i);
  if (p === "@cut") return !!st.cut;
  const e = p[0] === "=" && hpNamed(p.slice(1));
  return !!e && e.tagName === "SUMMARY" && e.parentElement.open;
}
function hpCoach(steps, topic, end) {
  hpStop();
  document.body.classList.remove("hp-front");
  document.querySelector(".hp-hello")?.remove();
  const ring = hpEl("i"), say = hpEl("div");
  ring.id = "hp-ring"; say.id = "hp-say"; say.setAttribute("role", "status");
  if (motionOk()) { ring.className = say.className = "go"; }
  ring.append(hpEl("i"));   // the part that beats
  // A click in the balloon must not close a menu it points at.
  for (const k of ["click", "pointerdown"]) say.addEventListener(k, (e) => e.stopPropagation());
  document.body.append(ring, say);
  hpC = { steps: steps.filter((s) => hpThere(s)), topic, end, k: -1, ring, say, undo: st.undo.length, id: st.id };
  hpStep(0);
  hpC.raf = requestAnimationFrame(hpFrame);
}
function hpStop() {
  if (!hpC) return;
  cancelAnimationFrame(hpC.raf); clearTimeout(hpC.wait);
  hpC.ring.remove(); hpC.say.remove(); hpC = null;
  document.body.classList.remove("hp-cuts", "hp-edge");
}
const hpX = (click) => { const x = hpBtn("icon-btn hp-x", click); x.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg>'; x.setAttribute("aria-label", T("Close")); return x; };
function hpStep(k) {
  const c = hpC, s = c.steps[k];
  Object.assign(c, { k, hit: false, ok: 0, back: 0, was: hpSnap(), e: undefined, key: "" });
  clearTimeout(c.wait); c.wait = 0;
  // The round buttons between the clips: always there when it is about them, away when they lie on the edge to drag.
  document.body.classList.toggle("hp-cuts", !!s?.[1]?.includes("@cut")); document.body.classList.toggle("hp-edge", !!s?.[1]?.includes("@edge"));
  const foot = hpEl("div", "hp-foot");
  if (s) {
    c.note = hpEl("p", "hp-note");
    foot.append(hpEl("span", "spacer"));
    if (k) foot.append(hpBtn("small hp-quiet hp-prev", () => hpStep(k - 1), T("Back")));
    // The tour goes on about the settings of a clip, so there must be one.
    const next = () => { if (c.end === "tour" && s[2] === "sel" && !st.sel.size) select(st.doc.items[0]?.id); hpStep(k + 1); };
    foot.append(hpBtn("small primary", next, k + 1 < c.steps.length ? T("Next", "help") : T("Done")));
    if (k) foot.querySelector(".hp-prev").setAttribute("aria-label", T("One step back"));
    // The first sentence says what to do; the rest is smaller.
    const [, what, more] = /^(.+?[.!?])\s+(.+)$/s.exec(T(s[0])) || [0, T(s[0]), ""], bar = hpEl("div", "hp-bar", ...c.steps.map((_, n) => hpEl("i", n <= k ? "on" : "")));
    bar.setAttribute("role", "img"); bar.setAttribute("aria-label", TF("Step {n} of {all}", { n: k + 1, all: c.steps.length }));
    c.say.replaceChildren(bar, hpX(hpStop), hpText(what, hpEl("p", "hp-what")), ...(more ? [hpText(more, hpEl("p", "hp-more-say"))] : []), c.note, foot);
  } else {
    if (c.end === "tour" || (c.steps.length === 1 && c.steps[0][2] === "next")) return hpStop();
    c.note = null;
    const n = st.undo.length - c.undo;
    if (n > 0) foot.append(hpBtn("small hp-quiet", () => { hpStop(); while (st.undo.length > c.undo) stUndo(); moSay(T("Your video is as it was.")); }, T("Put it back")));
    foot.append(hpEl("span", "spacer"), hpBtn("small primary", () => { const t = c.topic; hpStop(); if (t) hpOpen("t:" + t.id); }, T("Back to Help")));
    c.say.replaceChildren(hpX(hpStop), hpEl("p", "hp-what", T("Done!")), hpEl("p", "hp-more-say", n > 0 ? T("Was it only to practise? Then put it back.") : T("Now you know where it is.")), foot);
  }
  hpLay();
}
function hpFrame() {
  const c = hpC;
  if (!c) return;
  if (!st.doc || st.id !== c.id || $("view-studio").classList.contains("hidden")) return hpStop();
  c.raf = requestAnimationFrame(hpFrame);
  const menu = hpMenu();
  c.ring.classList.toggle("held", hpDown || !!menu && !menu.contains(c.e));   // while you drag nothing is dark, and a menu that opened isn't either
  const s = c.steps[c.k];
  if (s && !c.wait && !hpDown && performance.now() > (c.next || 0)) {
    c.next = performance.now() + HP_PACE.look;
    // Done and quiet for a moment: a tick, and on to the next one.
    c.ok = hpIsDone(c, s) ? c.ok + 1 : 0;
    if (c.ok >= (s[2] === "edit" ? 6 : 2)) { c.say.classList.add("ok"); c.wait = setTimeout(() => { if (hpC === c) { c.say.classList.remove("ok"); hpStep(c.k + 1); } }, HP_PACE.tick); }
  }
  hpLay();
}
// The ring and the balloon go where the place is now: it may scroll, or be in a menu that opens.
function hpLay() {
  const c = hpC, s = c?.steps[c.k];
  if (!c) return;
  const { e, last } = s?.[1] ? hpPlace(s[1]) : { e: null, last: true };
  if (e !== c.e || last !== c.last) {
    c.e = e; c.last = last;
    e?.scrollIntoView({ block: "nearest", inline: "nearest" });
    // A long clip: its visible part is enough. A small thing on the timeline comes into view.
    if (c.note) c.note.textContent = last ? "" : e ? T("First click here.") : T("You don't see it now. Click Next, or close this.");
  }
  if (c.note && e && last) { const g = e.disabled && HP_GREY[e.id]; const t = g ? hpPlain(g) : ""; if (c.note.textContent !== t) c.note.textContent = t; }
  // The part of it that can be seen.
  let r = null;
  if (e) {
    r = e.getBoundingClientRect(); r = { l: r.left, t: r.top, r: r.right, b: r.bottom };
    for (const id of ["st-tl", "st-inspect", "st-panel", "st-tabs"]) if ($(id).contains(e) && $(id) !== e) { const q = $(id).getBoundingClientRect(); r = { l: Math.max(r.l, q.left), t: Math.max(r.t, q.top), r: Math.min(r.r, q.right), b: Math.min(r.b, q.bottom) }; }
    // A panel that is drawn again starts at its top: bring the place back, but don't fight somebody who scrolls.
    if (r.r - r.l < 1 || r.b - r.t < 1) { r = null; if (c.back++ < 6) e.scrollIntoView({ block: "nearest", inline: "nearest" }); }
  }
  const w = c.say.offsetWidth, h = c.say.offsetHeight, key = r ? [r.l, r.t, r.r, r.b, w, h, innerWidth, innerHeight].map(Math.round).join() : "none" + w + "," + h + innerWidth + "," + innerHeight;
  if (key === c.key) return;
  c.key = key;
  c.ring.classList.toggle("on", !!r); c.ring.classList.toggle("small", !!r && Math.min(r.r - r.l, r.b - r.t) <= 26);
  if (r) Object.assign(c.ring.style, { left: r.l - 4 + "px", top: r.t - 4 + "px", width: r.r - r.l + 8 + "px", height: r.b - r.t + 8 + "px" });
  const [x, y] = hpSpot(r, w, h);
  c.say.style.left = x + "px"; c.say.style.top = y + "px";
}
// Where the balloon goes: next to what it is about, never on it.
function hpSpot(r, w, h, under) {
  const top = parseFloat(getComputedStyle(document.body).getPropertyValue("--tb")) || 0, W = innerWidth, H = innerHeight, gap = 14;
  const fit = (x, y) => [clamp(x, 8, Math.max(8, W - w - 8)), clamp(y, top + 8, Math.max(top + 8, H - h - 8))];
  if (!r) return fit((W - w) / 2, H - h - 20);
  const cx = (r.l + r.r) / 2 - w / 2, cy = (r.t + r.b) / 2 - h / 2;
  const v = [[r.r + gap, cy], [r.l - w - gap, cy], [cx, r.t - h - gap], [cx, r.b + gap]].map(([x, y]) => fit(x, y));
  if (under) v.unshift(fit(r.r - w, r.b + 8));   // the question mark: under it
  const over = ([x, y]) => Math.max(0, Math.min(x + w, r.r + 6) - Math.max(x, r.l - 6)) * Math.max(0, Math.min(y + h, r.b + 6) - Math.max(y, r.t - 6));
  return v.find((p) => !over(p)) || v.sort((a, b) => over(a) - over(b))[0];
}
addEventListener("pointerdown", () => { hpDown = true; }, true);
for (const k of ["pointerup", "pointercancel"]) addEventListener(k, () => { hpDown = false; }, true);
addEventListener("click", (e) => { if (hpC?.last && hpC.e?.contains(e.target)) hpC.hit = true; }, true);

// ---------- the tour ----------
function hpTour() {
  localStorage.setItem("hp-tour", "1");
  document.querySelector(".hp-hello")?.remove();
  if (st.sel.size || st.cut) select(null);
  hpCoach(HP_TOUR[total() ? "full" : "empty"], null, "tour");
}
// The first time: a card that asks. It goes away by itself as soon as somebody starts working.
function hpHello() {
  if (!HP.tour || !HP.coach || localStorage.getItem("hp-tour") || document.querySelector(".hp-hello")) return;
  const no = () => { localStorage.setItem("hp-tour", "1"); card.remove(); };
  const card = hpEl("div", "hp-hello" + (motionOk() ? " go" : ""), hpEl("div", "hp-card", hpEl("b", "", T("First time here?")), hpEl("p", "", T("In one minute you see where everything is.")),
    hpEl("div", "hp-foot", hpBtn("small hp-quiet", no, T("No, thanks")), hpBtn("small primary", hpTour, T("Show me around")))));
  const art = hpEl("div", "hp-art", ...["", "sound", "done", "scissors"].map((k) => hpEl("i", "", k && hpIco(k)))); art.setAttribute("aria-hidden", "true");
  card.firstChild.prepend(art);
  card.firstChild.setAttribute("role", "dialog"); card.firstChild.setAttribute("aria-label", T("First time here?"));
  // Next to the card: that is no, too. What is under it stays as it was.
  card.addEventListener("pointerdown", (e) => { e.stopPropagation(); if (e.target === card) no(); });
  card.addEventListener("dblclick", (e) => e.stopPropagation());
  $("view-studio").append(card);
  card.querySelector(".primary").focus({ preventScroll: true });
}

// ---------- the question mark next to a word ----------
// A small card with what it is for, and the way to the steps. Without a text of its own it opens Help right away.
function hpTip(at, t) {
  const again = hpTip.now?.at === at, go = () => { hpTipOff(); hpStop(); if (st.tab !== "help") hp.from = st.tab; hpOpen("t:" + t.id); };
  hpTipOff();
  if (again) return;
  if (!t.a && !t.s) return go();
  const card = hpEl("div", "hp-tip", hpText(t.a || t.s, hpEl("p")), hpEl("div", "hp-foot", hpEl("span", "spacer"), hpBtn("small primary", go, T("Show me how"))));
  const off = (e) => { if (!card.contains(e.target) && !at.contains(e.target)) hpTipOff(); };
  document.body.append(card); at.classList.add("on");
  const r = at.getBoundingClientRect(), [x, y] = hpSpot({ l: r.left, t: r.top, r: r.right, b: r.bottom }, card.offsetWidth, card.offsetHeight, true);
  card.style.left = x + "px"; card.style.top = y + "px";
  addEventListener("pointerdown", off, true); addEventListener("wheel", off, true);
  hpTip.now = { at, card, off };
}
function hpTipOff() {
  const n = hpTip.now;
  if (!n) return;
  hpTip.now = null; n.card.remove(); n.at.classList.remove("on");
  removeEventListener("pointerdown", n.off, true); removeEventListener("wheel", n.off, true);
}

// ---------- opening ----------
function hpOpen(page) {
  if (page != null) hp.path = page ? [page] : [];
  document.body.classList.add("hp-front");
  if (st.tab !== "help") stTab("help"); else hpGoNow();
}
function hpGoNow() { hpDraw(); $("st-panel").scrollTop = 0; }
// F1: help with what is selected, else with the tab that is open. Once more: back.
function hpF1() {
  hpStop();
  const seen = hpSeen($("st-panel"));
  if (st.tab === "help" && seen) { document.body.classList.remove("hp-front"); return stTab(hp.from || "clips"); }
  if (st.tab !== "help") hp.from = st.tab;
  hp.q = "";
  hpOpen("");
}
// Called by help-keys.js, before anything else in the page hears the key.
function hpKey(e) {
  if (!st.doc || $("view-studio").classList.contains("hidden") || settingsOpen()) return;
  const stop = () => { e.preventDefault(); e.stopImmediatePropagation(); };
  if (e.key === "F1" && !e.ctrlKey && !e.altKey && !e.shiftKey) { stop(); if ($("st-ex").classList.contains("hidden")) hpF1(); return; }
  if (e.key !== "Escape" || document.querySelector(".share-menu:not(.closing)")) return;
  if (hpC) { stop(); return hpStop(); }
  const hello = document.querySelector(".hp-hello"); if (hello) { stop(); localStorage.setItem("hp-tour", "1"); return hello.remove(); }
  if (hpTip.now) { stop(); return hpTipOff(); }
  const field = e.target.closest?.("#st-panel .hp input");
  if (field?.value) { stop(); field.value = ""; return field.dispatchEvent(new Event("input")); }
  // In Help, Esc goes one page back before it does anything else.
  if (e.target.closest?.("#st-panel .hp") && hp.path.length) { stop(); hpGo("", -1); }
}

addEventListener("DOMContentLoaded", () => {
  for (const [k, p] of Object.entries(HP_ICONS)) I[k] ??= p;
  // In a small window the settings lie over the panel. Help comes to the front and keeps the selection.
  const tab = document.querySelector('#st-tabs [data-tab="help"]');
  tab.onclick = () => { if (st.tab !== "help") hp.from = st.tab; const again = st.tab === "help" && hpSeen($("st-panel")); hpOpen(again ? "" : undefined); };
  $("st-tabs").addEventListener("click", (e) => { if (!e.target.closest('[data-tab="help"]')) document.body.classList.remove("hp-front"); }, true);
  let last = "";
  const look = () => {
    if (!st.doc) return;
    if (HP.marks) for (const h of $("st-inspect").querySelectorAll("h2, h3, summary")) {
      if (h.querySelector(".hp-q")) continue;
      const own = (h.firstChild?.data || "").trim(), id = Object.keys(HP_MARKS).find((en) => T(en) === own), t = id && hpTopic(HP_MARKS[id]);
      if (!t || !hpHas(t)) continue;
      const w = hpEl("span", "hp-w", own), b = hpBtn("hp-q", (e) => { e.preventDefault(); e.stopPropagation(); hpTip(b, t); });
      b.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M8.2 8.6a3.8 3.8 0 1 1 5.6 3.4c-1.2.7-1.8 1.4-1.8 2.8M12 18.6v.1"/></svg>';
      b.title = hpPlain(t.q); b.setAttribute("aria-label", TF("Help: {topic}", { topic: hpPlain(t.q) }));
      h.firstChild.replaceWith(w); h.classList.add("hp-h"); w.after(b);
    }
    if (hpTip.now && !hpTip.now.at.isConnected) hpTipOff();
    const now = [...st.sel].join() + "|" + (st.cut || "") + "|" + hpNow();
    if (now === last) return;
    // Something else was clicked: in a small window its settings come first again.
    if (last && now.split("|").slice(0, 2).join() !== last.split("|").slice(0, 2).join()) document.body.classList.remove("hp-front");
    last = now;
    if (st.tab === "help" && !hp.path.length && !hp.q) hpDraw();
  };
  new MutationObserver(look).observe($("st-inspect"), { childList: true });
  new MutationObserver(() => { if (!$("view-studio").classList.contains("hidden") && st.doc) setTimeout(hpHello, 600); else document.querySelector(".hp-hello")?.remove(); }).observe($("view-studio"), { attributes: true, attributeFilter: ["class"] });
  $("st-tl").addEventListener("pointerup", () => { if (document.querySelector(".hp-hello") && st.undo.length) { localStorage.setItem("hp-tour", "1"); document.querySelector(".hp-hello").remove(); } });
  I18N.onLang(() => { hpIndex = null; hpStop(); });
});
