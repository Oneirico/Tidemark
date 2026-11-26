// tidemark sweep … — kept so the JavaScript CLI's command still works until
// the JavaScript is deleted (ADR-0003 §2.6 step 5). The sweep itself is
// src/sweep/main.mjs, which stands alone; its header names the arguments and
// the credentials.
export { runSweep } from "../sweep/main.mjs";
