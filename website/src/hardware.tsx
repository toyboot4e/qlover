import type { ReactElement } from "react";

const ordinary: Topic = {
  href: "/hardware/",
  title: "Ordinary keyboards",
  description: "Write steno with the keyboard that you have.",
  content: (
    <>
      <p>
        You can start steno with the keyboard that you have, because Qlover reads ordinary keyboards
        too. <a href="/demo/">The demo</a> shows how that feels in the browser.
      </p>
      <p>
        To write steno on your keyboard, turn on Keyboard at the top of the Qlover window. The
        letter keys then write strokes in every application until you turn steno off.
      </p>
      <p>
        The best ordinary keyboards for steno have <strong>N-key rollover</strong>, which means that
        they read any number of keys at once. <a href="/demo/#rollover">Test your keyboard</a> in
        the demo.
      </p>
      <h2 id="rollover">If your keyboard misses keys</h2>
      <p>
        A keyboard without N-key rollover can miss some keys of a large chord. If yours does, set{" "}
        <code>chord_mode</code> to <code>arpeggiate</code> in the{" "}
        <a href="/docs/config/">configuration</a>. You can then press the keys of a chord one after
        another, and the space bar ends the stroke.
      </p>
      <h2 id="qwerty">If you want to use steno along with QWERTY</h2>
      <p>
        You can learn steno and still type with QWERTY, or with any other layout that you use. There
        are three ways to have both:
      </p>
      <ul>
        <li>
          You can turn steno on and off in Qlover. While steno is off, your keyboard types as it
          always did.
        </li>
        <li>
          You can give steno a layer of its own on a keyboard with QMK or ZMK. Your layout stays on
          the first layer, and a key switches to the layer with the steno keys.{" "}
          <a href="/hardware/firmware/#layers">Set up a steno layer</a>, or get the{" "}
          <a href="https://stenokeyboards.com/">Polyglot</a>, which types both steno and QWERTY.
        </li>
        <li>
          You can use two keyboards. Qlover reads the{" "}
          <a href="/hardware/steno-keyboards/">steno keyboard</a>, and your ordinary keyboard types
          as before while Keyboard is off in Qlover.
        </li>
      </ul>
    </>
  ),
};

const steno: Topic = {
  href: "/hardware/steno-keyboards/",
  title: "Steno keyboards",
  description: "Where to buy a steno keyboard, and which protocols Qlover reads.",
  content: (
    <>
      <p>
        A steno keyboard has only the keys that steno needs, and it reads all of them at once. These
        shops sell steno keyboards to hobbyists:
      </p>
      <ul>
        <li>
          <a href="https://stenokeyboards.com/">StenoKeyboards</a>, by{" "}
          <a href="https://github.com/petercpark">Peter Park</a>, sells the Uni v4, the Asterisk and
          the Polyglot. The Polyglot types QWERTY too.
        </li>
        <li>
          <a href="https://nollelectronics.com/">Nolltronics</a>, by{" "}
          <a href="https://nolltronics.com/about/">Nathan Olivares and Lenno Liu</a>, sells the
          EcoSteno, which is for beginners, and the Multisteno.
        </li>
        <li>
          <a href="https://shop.chenonetta.com/">Chenonetta</a> sells the{" "}
          <a href="https://shop.chenonetta.com/product/jarne-the-ultimate-keyboard/">Jarne</a> by{" "}
          <a href="https://lim.au/">Jeffrey Lim</a>, which comes with embedded steno. Chenonetta
          also sells the <a href="https://shop.chenonetta.com/product/jarne-blade/">Jarne Blade</a>,
          but says that its switches are not ideal for steno.
        </li>
        <li>
          <a href="https://shop.yushakobo.jp/products/11895">Yusha Kobo</a>, in Japan, sells the kit
          of the <a href="https://github.com/JEEBIS27/Mejiro31">Mejiro31</a> by{" "}
          <a href="https://github.com/JEEBIS27">JEEBIS</a>, a keyboard for the Japanese steno system
          Mejiro.
        </li>
      </ul>
      <p>
        The <a href="https://plover.wiki/index.php/Supported_hardware">Plover wiki</a> lists more
        steno keyboards.
      </p>
      <h2 id="protocols">Protocols</h2>
      <p>
        Qlover reads a steno keyboard if it speaks Plover HID, or a protocol of serial ports, such
        as Gemini PR:
      </p>
      <ul>
        <li>
          A Plover HID keyboard works as soon as you plug it in, but Linux needs a{" "}
          <a href="/docs/trouble_shooting/#permissions">permission</a> first.
        </li>
        <li>
          A Gemini PR keyboard works after you turn on Gemini PR at the top of the Qlover window.
          Linux needs a <a href="/docs/trouble_shooting/#permissions">permission</a> for it too. The
          same goes for TX Bolt, Passport, ProCAT and Stentura, which older steno machines speak.
        </li>
      </ul>
      <p>
        <a href="/docs/platforms/#machines">Machines</a> in the docs tells more about the protocols.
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
        If your keyboard runs QMK or ZMK, its firmware can send strokes to Qlover by a{" "}
        <a href="/hardware/steno-keyboards/#protocols">steno protocol</a>, as a steno keyboard does.
      </p>
      <h2 id="qmk">QMK</h2>
      <p>
        QMK has Gemini PR and Plover HID built in. To choose one, add its line to{" "}
        <code>rules.mk</code>:
      </p>
      <ul>
        <li>
          <code>STENO_ENABLE = yes</code> turns on Gemini PR.
        </li>
        <li>
          <code>PLOVER_HID_ENABLE = yes</code> turns on Plover HID.
        </li>
      </ul>
      <p>
        The docs of QMK explain the rest in{" "}
        <a href="https://docs.qmk.fm/features/stenography">Stenography in QMK</a>.
      </p>
      <h2 id="zmk">ZMK</h2>
      <p>
        ZMK speaks Plover HID once you add the module{" "}
        <a href="https://github.com/petercpark/zmk-hid-io-plover-hid">zmk-hid-io-plover-hid</a>.
      </p>
      <h2 id="layers">A dedicated steno layer</h2>
      <p>
        With a steno layer, one keyboard types both QWERTY and steno, and Qlover can stay on. The
        keyboard sends strokes only while the steno layer is active.
      </p>
      <p>
        Keep QWERTY, or the layout that you use, on the first layer, and put the steno keys on a
        second layer. Each layer needs a key that switches to the other one, such as{" "}
        <code>TG(1)</code> in QMK.
      </p>
      <p>
        For QMK, see{" "}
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
        Qlover can run on the keyboard itself. The keyboard then translates your strokes and types
        the text, so it works on any computer without installing anything there.
      </p>
      <p>
        Use QMK if you can, because only the QMK module has run on a real keyboard so far. There are
        modules for ZMK and RMK too.
      </p>
      <p>
        <a href="/docs/firmware/">Firmware</a> in the docs tells how to set up each module. The code
        is in{" "}
        <a href="https://github.com/toyboot4e/qlover/blob/main/qlover-firmware/README.md">
          qlover-firmware
        </a>{" "}
        on GitHub.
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
