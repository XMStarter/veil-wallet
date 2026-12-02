# Veil design

The visual language comes from the logo: a profile under a veil, drawn in
charcoal on a milk-white ground, with two thin threads (navy and crimson) and
a small gold crown.

![Veil logo](../app/assets/brand/veil-logo.jpg)

## Principles

- **One main action per screen.** Home has the balance and two buttons.
  Everything else lives in the activity list and in Settings.
- **Status in words.** Tor and sync state are always visible and always
  written out ("Tor connected", "Syncing, N blocks left", "Ready"). Colour
  alone never carries meaning.
- **Addresses are made to be checked.** Monospaced, in groups of four
  characters, with the beginning and the end emphasised.
- **No decoration.** No illustrations inside the app apart from the logo, no
  gradients, no animation except progress.
- **One layout everywhere.** Desktop uses the same single column as the
  phone, in a narrow window.

## Colour

| Token | Value | Use |
|---|---|---|
| Ground | `#FDFDFB` | Screen background |
| Surface | `#F4F3EF` | Address blocks, notices |
| Field | `#FFFFFF` | Input fields, QR code background |
| Ink | `#2F3033` | Text, primary button |
| Muted | `#66676B` | Secondary text |
| Hairline | `#E4E2DD` | Dividers |
| Field border | `#8A8B8F` | Input outlines |
| Thread navy | `#2C3E6B` | Incoming amounts |
| Thread crimson | `#A3324A` | Outgoing amounts, warnings |
| Gold | `#B08D4C` | Small decorative marks only, never text |

Navy and crimson are the two threads of the veil in the logo. Incoming and
outgoing amounts also carry a plus or minus sign and a label, so they can be
told apart without colour.

The light theme is the default. A dark theme is available in Settings: the
logo turned over, milk-white on charcoal, with the two threads lightened
until they read on it.

| Token | Dark value |
|---|---|
| Ground | `#1B1C1F` |
| Surface | `#26272B` |
| Field | `#121315` |
| Ink | `#EDECE8` |
| Muted | `#A3A4A8` |
| Hairline | `#3A3B40` |
| Field border | `#7C7D82` |
| Thread navy | `#8FA5DB` |
| Thread crimson | `#E08A9B` |
| Gold | `#C7A566` |

A QR code stays dark on white in both themes: that is what scanners read.

## Type

| Role | Typeface | Use |
|---|---|---|
| Display | Cormorant Garamond | Screen titles, the balance, amounts |
| Interface | Jost | Labels, buttons, body text |
| Monospace | JetBrains Mono | Addresses, word numbers |

Screen titles and button labels are uppercase with wide letter spacing, as
in the logo's wordmark. Numbers use lining, tabular figures.

All three typefaces cover Latin and Cyrillic and are licensed under the SIL
Open Font License. They are bundled with the app; nothing is fetched at
runtime.

## Controls

- Buttons are 54 px high with a 2 px corner radius. The primary button is
  filled with Ink; the secondary button is outlined. What a screen offers
  without pressing it on anyone (going back, locking) is a button of words
  only.
- A QR code is drawn in Ink on Field, each module a whole number of
  pixels, with the quiet zone the standard asks for.
- Every touch target is at least 44 px.
- Body text contrast is at least 4.5:1 against its background.

## Screens

1. **Start.** Logo, Create wallet, Restore from recovery phrase. The
   logo is the largest thing on the screen and stands in the middle of
   what the buttons leave. Of its picture only the part with the drawing
   and the wordmark is shown, without the white ground around them, and
   it is drawn as large as the picture has pixels for and no larger: a
   pixel of the picture is never spread over more than a pixel of the
   screen, so on a phone of 1080 pixels across the drawing takes about
   half the width. A larger logo needs a larger picture than the one of
   1280 by 859 there is. The small words under the wordmark are too
   small in the picture to be read on any screen, so they are set as
   text, between two thin lines as in the picture. On a low screen or
   with large type the logo is drawn smaller and nothing under it is
   pushed out. In the light theme the picture's white ground is made one
   with the screen's; in the dark theme the logo stands on a white card.
   Restore
   opens a form for the phrase and, for 25-word phrases, the creation date.
   Where the app offers bridges, which it does not for now, a line of
   words under the two buttons says how the Tor bridges stand and leads
   to where they are set; the screen that asks for the password of a
   wallet has the same line. If the settings file could not be read, a
   screen with a warning and two buttons then comes before either: set
   bridges, or go on without.
   Above the buttons an app for stagenet says which network it is for:
   that this is the test network and that it does not work with real
   funds, which is also said under the balance on Home and where the
   wallet is opened. Built for the main network, the first screen
   says nothing about the network: the owner took the warning off it.
   That the wallet holds real money, that nobody outside the project
   has audited Veil, and not to keep more in it than one can afford to
   lose is said under About Veil, marked with the crimson line, and not
   under every balance.
2. **Recovery phrase.** Sixteen numbered words, a warning, and a
   confirmation button. Followed by a check of three words.
3. **Home.** Balance (tap to hide, which hides every amount on the
   screen), available and pending amounts, Tor and sync status, Receive and
   Send, recent activity, and a quiet way to lock the wallet. A
   synchronisation under way shows a line that fills, and says which of
   its steps it is at: connecting to a node, until one has answered; so
   many blocks left, from the moment a node has answered, which is
   before the first blocks have come and can be minutes before on the
   main network; and synchronising, when it is level and finishing.
   Recent activity is the latest five payments. An entry that went out
   and carried nothing, which is a transaction whose only cost was its
   fee, is no payment and is listed neither here nor in the journal.
   Where the wallet has
   more, a button of words under them, "All activity", with how many
   payments there are in plain words under its label, leads to the
   journal; with five payments or fewer there is no such button, since
   it would lead to nothing new.
   An amount in a list of payments, here and in the journal, is written
   with eight decimal places at most: rounded to the nearest and up
   from a half, with no zeros at its end beyond the two places every
   amount has (`2.50`, not `2.50000000`), and never as nothing where it
   is something, so an amount too small for eight places is written as
   it stands. An amount keeps all its digits on the screen: where it is
   too wide for its share of the row it is drawn smaller, never cut,
   and the words on its left wrap. The balance, what is available and
   what is pending are exact, to the twelfth place, and so is
   everything on Send and on the screen of one payment, which a row
   leads to when it is pressed.
   Where the app is told a price of XMR in US dollars, each payment says
   under its amount what it is worth, in the secondary type, with a sign
   for "about" (`≈ $191.50`, in Russian `≈ 191,50 $`), and one line under
   the heading says that the dollars are at today's rate: there is one
   price for every payment, since a price for the day of each would have
   to be asked for by date. Hidden amounts are hidden in dollars too, and
   without a price no dollar is named. The price is asked for only
   where the user has switched that on in Settings, and until a source
   has answered there is none.
   The balance says its dollars too, in one line right under it, in the
   muted colour and the size of body text, so that the balance in XMR
   stays the one large thing; a balance of nothing does not say that it
   is worth nothing.
4. **Journal.** Every payment of the wallet, newest first, in the rows
   Home draws, under a heading for each month ("NOVEMBER 2026") in the
   type of a part's heading. Above the first, in the secondary type:
   how many payments there are, with a price that the dollars are at
   today's rate, and, unless a synchronisation has just finished (none
   yet, one under way, or one that failed), that the list is as of the
   last one that did. A payment whose outcome is not known is said
   here too, as a warning: it may not be in the list yet, and its
   absence is not to be read as "not sent". The list scrolls between
   the title and two buttons of words that stay where they are: hide or
   show amounts, and back. Amounts are hidden or shown here as on Home,
   and what is changed on one of the two screens holds on the other.
   There is no filter and no search. The list builds only the rows on
   show, so a long history costs nothing to open. A wallet restored on
   the device lists only what came after the restore, here and on Home
   (concept, "A restored wallet's journal begins with the restore"); the
   balance is whole all the same.
5. **Payment.** One payment, opened by pressing its row on Home or in
   the journal. Which way it went, in words, and its amount in the
   large type and the thread's colour, with its sign: the amount itself,
   to the twelfth place, where a list shows eight; under it the dollars
   where there is a price. Then a line for each thing, its name in the
   secondary type and what it stands at on the right: when, the state
   (not confirmed yet, so many of ten confirmations, confirmed, failed),
   the network fee of a payment that went out, the number of the address
   a payment came to, and the block. Then the identifier of the
   transaction as an address is shown, in groups of four with its ends
   emphasised, and one outlined button that copies it; it is taken out
   of the clipboard a minute later, as an address is, and the screen
   says so. A notice says that looking at a payment in the wallet
   tells nobody anything about it, and that a block explorer learns
   which transaction the user is interested in only if the user copies
   the identifier and looks it up there; it was first worded as the
   second half alone, which read as if the screen itself gave something
   away. Under a payment
   that went out, in the secondary type: the wallet does not show whom
   it went to. Where amounts are hidden, the amount, its dollars and the
   fee are not shown and a line says that amounts are hidden; the rest
   is. There is no total of amount and fee: the core reports none for a
   past payment, and the interface adds no money up.
6. **Receive.** QR code, the number of the address, the address itself,
   Copy, and a way to ask for a new address. On a phone also Share, which
   hands the address to another app; a desktop has nothing to share into.
7. **Send.** A form: the address, with Paste, and the amount, or
   everything. Then a review: the address in groups of four, the amount,
   the fee, the total, a warning if coins from several addresses are
   combined, and the one button that sends. Then the outcome: sent, or not
   known, which is a warning and never a failure. While a transaction is
   being built or handed over, a line moves and words say what is waited
   for.
8. **Settings.** One line for each thing, saying how it stands and leading
   to where it is changed: Tor status, node, bridges, password, auto-lock,
   show recovery phrase, language, theme, prices in dollars, removing the
   wallet, and, last,
   what this app is a build of. That last line leads to About Veil: the
   version and the commit, where the source is, and a line for each part
   of the package that leads to its licence texts, each text on a line
   that names what it comes with. A licence is shown as its authors wrote
   it, in its own language, in the secondary type; it can be selected and
   copied. A choice
   among a few is a list in which the one in force says so in a word.
   Prices in dollars are a choice of two, not shown and shown, with
   what switching them on means said on the same screen: who is asked,
   through Tor, and what they learn.
   Removing the wallet and showing the phrase ask for the password. On a
   phone that can, there is a line for opening the wallet with a
   fingerprint or a face; its screen says what that means before the one
   button that switches it on, for the password, and the screen that
   opens the wallet then has a second button under the first. The
   question for the fingerprint itself is Android's and looks like
   Android's.

## Language

The interface ships in English and Russian. By default it follows the device
language and falls back to English.

## To do

- A vector version of the logo. The repository currently has a raster image,
  whose white background shows as a faint box on the start screen.
- A simplified mark for the app icon. The full illustration does not read at
  icon size. Until there is one, the icon on Android is the profile under
  its veil cut out of the logo, without the wordmark.
  The mark next to the notice that a wallet is open, which Android draws
  in one colour from a shape, is a ring with one half filled until then.
