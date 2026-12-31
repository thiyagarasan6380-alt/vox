/** On screen a web address shrinks to its site name; copying still gives all of it. */
export const compact = (text: string) => text.replace(/^https?:\/\/(?:www\.)?([^/\s]+)\S*$/gm, "$1");
