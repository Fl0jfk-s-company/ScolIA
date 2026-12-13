import "server-only";
import {
  getOvhSmsCreditsCore,
  readOvhConfig,
  sendOvhSmsCore,
  type OvhDeps,
  type OvhSendResult,
} from "./ovh-core";

export type { OvhDeps, OvhSendResult } from "./ovh-core";
export { ovhSignature, readOvhConfig } from "./ovh-core";

/** Configuration OVH SMS complète présente dans l'environnement ? */
export function isOvhSmsConfigured(): boolean {
  return readOvhConfig() !== null;
}

export function sendOvhSms(
  input: { sender: string; receivers: string[]; message: string },
  deps?: OvhDeps,
): Promise<OvhSendResult> {
  return sendOvhSmsCore(input, deps);
}

/** Crédits SMS restants, ou null si indisponible. */
export function getOvhSmsCredits(deps?: OvhDeps): Promise<number | null> {
  return getOvhSmsCreditsCore(deps);
}
