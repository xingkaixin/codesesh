import { iconSpriteSvg } from "../lib/icons";

export const prerender = true;

export function GET(): Response {
  return new Response(iconSpriteSvg, {
    headers: {
      "Content-Type": "image/svg+xml; charset=utf-8",
    },
  });
}
