# Licensing

**English** · [Русский](../ru/licensing.md)

## In one sentence

Thermik is free to use, including in commercial games, unless your company is large — then you
need a paid commercial license.

The full terms are in [LICENSE](../../LICENSE), which is the
[PolyForm Small Business License 1.0.0](https://polyformproject.org/licenses/small-business/1.0.0).
This page explains it in plain language. Where the two disagree, the license wins.

## Who can use it for free

You do not pay if you are:

- an individual, working alone or as a hobby;
- a company with **fewer than 100 people** (employees plus independent contractors) **and less
  than 1,000,000 USD total revenue** in the prior tax year.

Both conditions must hold. The revenue figure is the whole company's, not one product's, and it
is adjusted for inflation from the 2019 base as the license describes.

## What you may do without paying

- Build games and applications with Thermik, 2D or 3D.
- **Sell them.** There is no royalty, no revenue share and no reporting to the maintainer. Money
  your game earns is yours.
- Keep your game's source code closed.
- Read, modify and fork the engine.
- Ship the engine as part of your product, including modified versions.

## What requires a commercial license

Any use for the benefit of a company that does not meet both conditions above. If your studio has
120 people, or 3,000,000 USD revenue, you need a commercial license before using Thermik in
production.

To get one, open an issue titled `commercial license` in the repository and describe your use:
company, product, platforms, expected scale. Price and terms are agreed per case, and the
agreement replaces the public license for that use.

## What you must keep

If you distribute the engine, or a product containing it, the recipient must also receive the
license text (or its URL) and the `Required Notice:` line from the top of [LICENSE](../../LICENSE).
This is the only paperwork the free tier requires — usually a line in your credits or a
`THIRD-PARTY-NOTICES` file.

## What this license does not restrict

PolyForm Small Business has no non-compete clause. A company below the threshold may fork
Thermik and even build a competing engine on it. If that ever becomes a real risk, the stricter
variants of the same family exist (PolyForm Noncompete, PolyForm Strict), but they also restrict
legitimate users, so the switch is not free.

## Contributions

Because the maintainer must be able to sell commercial licenses, all rights in contributed code
must end up with the maintainer. Submitting a pull request means agreeing to the terms in
[CONTRIBUTING](../../CONTRIBUTING.md#contributions-and-rights). Do not contribute code you cannot
license this way — for example code copied from a project under a copyleft license.

## Status of the license itself

- Not an open source license in the OSI sense: it restricts use by large companies. It is
  **source-available**. Some corporate legal departments reject anything that is not OSI-approved,
  and that is a real cost of this choice.
- The SPDX identifier is `PolyForm-Small-Business-1.0.0`, so the future `Cargo.toml` will declare
  `license = "PolyForm-Small-Business-1.0.0"`.
- Publishing to a package registry may have its own rules about non-OSI licenses. Verify before
  the first publish.
- This page is an explanation, not legal advice. For a commercial agreement, have a lawyer look
  at it.
