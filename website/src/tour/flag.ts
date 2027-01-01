/** The value of an attribute that is there or not. */
export function flag(isSet: boolean): "" | undefined {
  if (isSet) {
    return "";
  }
  return undefined;
}
