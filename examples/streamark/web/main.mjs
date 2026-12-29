import { StreamParser } from "./gen/Streamark.mjs"
import { mountStreamark } from "./player.mjs"

const tour = await fetch("./language-tour.md")
if (!tour.ok) throw new Error("Could not load the Meta language tour")
mountStreamark(document.querySelector("main"), document.querySelector("nav"), StreamParser, await tour.text())
