import type { ReactElement } from "react";

const ordinary: Topic = {
  href: "/hardware/",
  title: "Ordinary keyboards",
  description: "Write steno with the keyboard that you have.",
  content: (
    <>
      <p>
        As in <a href="/demo/">the demo</a>, Qlover can read ordinary keyboards, so start with the
        one that you have. The best ones for steno have <strong>N-key rollover</strong>: they read
        any number of keys at once. <a href="/demo/#rollover">Test yours in the demo</a>.
      </p>
      <p>
        Turn your keyboard on at the top of the window. Its letters are then strokes in every
        application, until you turn steno off.
      </p>
      <h2 id="qwerty">If you want to use steno along with QWERTY</h2>
      <p>You keep QWERTY, or any other layout that you type with. There are three ways:</p>
      <ul>
        <li>
          <strong>Switch in Qlover.</strong> While steno is off, your keyboard types as it always
          did. This needs nothing else.
        </li>
        <li>
          <strong>Give steno a layer of its own.</strong> With QMK or ZMK, your layout stays on the
          first layer of the keyboard, and a dedicated steno layer has the steno keys. A key
          switches between them. See <a href="/hardware/firmware/#layers">how to set it up</a>. The{" "}
          <a href="https://stenokeyboards.com/">Polyglot</a> types both too.
        </li>
        <li>
          <strong>Use two keyboards.</strong> Qlover reads only the{" "}
          <a href="/hardware/steno-keyboards/">steno keyboard</a>, and the other one types as
          before.
        </li>
      </ul>
      <h2 id="rollover">If it misses keys</h2>
      <p>
        Without N-key rollover, a keyboard can miss some keys of a large chord. If yours does, set{" "}
        <code>chord_mode</code> to <code>arpeggiate</code> in the{" "}
        <a href="/docs/config/">configuration</a>: you then press the keys one after another, and
        the space bar ends the stroke.
      </p>
    </>
  ),
};

const steno: Topic = {
  href: "/hardware/steno-keyboards/",
  title: "Steno keyboards",
  description: "Where to get a steno keyboard, and what it has to speak.",
  content: (
    <>
      <p>
        Steno keyboards have only the keys that steno needs, and read all of them at once. These
        shops sell them to hobbyists:
      </p>
      <ul>
        <li>
          <a href="https://stenokeyboards.com/">StenoKeyboards</a>, by{" "}
          <a href="https://github.com/petercpark">Peter Park</a>: the Uni v4, the Asterisk, and the
          Polyglot, which types QWERTY too
        </li>
        <li>
          <a href="https://nollelectronics.com/">Nolltronics</a>, by{" "}
          <a href="https://nolltronics.com/about/">Nathan Olivares and Lenno Liu</a>: the EcoSteno,
          for beginners, and the Multisteno
        </li>
        <li>
          <a href="https://shop.chenonetta.com/">Chenonetta</a>: the{" "}
          <a href="https://shop.chenonetta.com/product/jarne-the-ultimate-keyboard/">Jarne</a> by{" "}
          <a href="https://lim.au/">Jeffrey Lim</a>, which comes with embedded steno, and the{" "}
          <a href="https://shop.chenonetta.com/product/jarne-blade/">Jarne Blade</a>, whose switches
          the shop calls not ideal for steno
        </li>
        <li>
          <a href="https://shop.yushakobo.jp/products/11895">Yusha Kobo</a>, in Japan: the kit of
          the <a href="https://github.com/JEEBIS27/Mejiro31">Mejiro31</a> by{" "}
          <a href="https://github.com/JEEBIS27">JEEBIS</a>, for the Japanese system Mejiro
        </li>
      </ul>
      <p>
        The <a href="https://plover.wiki/index.php/Supported_hardware">Plover wiki</a> lists more.
      </p>
      <h2 id="protocols">Protocols</h2>
      <p>Qlover reads steno keyboards that speak one of these:</p>
      <ul>
        <li>
          <strong>Plover HID</strong>: works once plugged in. Linux needs a{" "}
          <a href="/docs/trouble_shooting/#permissions">permission</a>.
        </li>
        <li>
          <strong>Gemini PR</strong>: turn it on at the top of the window.
        </li>
      </ul>
      <p>
        See <a href="/docs/platforms/#machines">Machines</a> for the details.
      </p>
    </>
  ),
};

const firmware: Topic = {
  href: "/hardware/firmware/",
  title: "Firmware",
  description: "Make a keyboard with QMK or ZMK speak a steno protocol.",
  content: (
    <>
      <p>
        A keyboard with open firmware can speak a{" "}
        <a href="/hardware/steno-keyboards/#protocols">steno protocol</a> itself.
      </p>
      <h2 id="qmk">QMK</h2>
      <p>
        QMK has both protocols built in. Set one of these in <code>rules.mk</code>:
      </p>
      <ul>
        <li>
          <code>STENO_ENABLE = yes</code> for Gemini PR
        </li>
        <li>
          <code>PLOVER_HID_ENABLE = yes</code> for Plover HID
        </li>
      </ul>
      <p>
        See <a href="https://docs.qmk.fm/features/stenography">Stenography in QMK</a>.
      </p>
      <h2 id="zmk">ZMK</h2>
      <p>
        ZMK speaks Plover HID with the module{" "}
        <a href="https://github.com/petercpark/zmk-hid-io-plover-hid">zmk-hid-io-plover-hid</a>.
      </p>
      <h2 id="layers">A dedicated steno layer</h2>
      <p>
        Keep QWERTY, or the layout that you use, on the first layer. Put the steno keys on a second
        one, with a key to get there and one to get back, such as <code>TG(1)</code> in QMK. The
        keyboard then sends strokes only from the steno layer, so Qlover can stay on.
      </p>
      <p>
        See{" "}
        <a href="https://docs.qmk.fm/features/stenography#configuring-qmk-for-steno">
          Configuring QMK for Steno
        </a>{" "}
        and <a href="https://docs.qmk.fm/feature_layers">Layers</a> in the docs of QMK.
      </p>
    </>
  ),
};

const embedded: Topic = {
  href: "/hardware/embedded/",
  title: "Embedded steno",
  description: "Run Qlover on the keyboard itself.",
  content: (
    <>
      <p>
        Qlover can run on the keyboard itself, which then translates the strokes and types on any
        computer without software there.
      </p>
      <p>
        It has modules for QMK, ZMK and RMK, of which only QMK has run on a real keyboard so far.
        See{" "}
        <a href="https://github.com/toyboot4e/qlover/blob/main/qlover-firmware/README.md">
          qlover-firmware
        </a>{" "}
        on GitHub, and <a href="/docs/firmware/">how to set it up</a>.
      </p>
    </>
  ),
};

/** A page about hardware. */
export interface Topic {
  readonly href: string;
  readonly title: string;
  readonly description: string;
  readonly content: ReactElement;
}

export const topics: readonly Topic[] = [ordinary, steno, firmware, embedded];
