import { maskPhone, normalizeFrenchMobile } from "@/app/lib/sms/gsm";

export type DestinataireDto = {
  id: string;
  userId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  phoneMasque: string | null;
  actif: boolean;
};

export function toDestinataireDto(d: {
  id: string;
  userId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  actif: boolean;
}): DestinataireDto {
  const e164 = d.phoneMobile ? normalizeFrenchMobile(d.phoneMobile) : null;
  return {
    id: d.id,
    userId: d.userId,
    displayName: d.displayName,
    email: d.email,
    phoneMobile: d.phoneMobile,
    phoneMasque: e164 ? maskPhone(e164) : null,
    actif: d.actif,
  };
}
