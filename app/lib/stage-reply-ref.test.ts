import { test } from "node:test";
import assert from "node:assert/strict";
import {
  findStageReplyRef,
  stageReplyAddress,
  stageReplyCode,
  stageReplyMessageId,
  stageReplySubjectTag,
} from "./stage-reply-ref";

const ref = { slug: "la-providence", code: stageReplyCode("jeton-a") };

test("le code change avec le jeton et reste stable pour un même jeton", () => {
  assert.equal(stageReplyCode("jeton-a"), ref.code);
  assert.notEqual(stageReplyCode("jeton-b"), ref.code);
  assert.match(ref.code, /^[a-z2-9]{12}$/);
});

test("retrouve la référence par l'adresse, l'objet, le fil ou le texte cité", () => {
  const address = stageReplyAddress("mailer@scolia.fr", ref)!;
  assert.equal(address, `mailer+la-providence--stg-${ref.code}@scolia.fr`);
  assert.deepEqual(findStageReplyRef({ addresses: [`"Stages" <${address}>`] }), ref);
  assert.deepEqual(
    findStageReplyRef({ subject: `TR: Re: [Stages] Convention ${stageReplySubjectTag(ref)}` }),
    ref,
  );
  assert.deepEqual(
    findStageReplyRef({ threadIds: [stageReplyMessageId(ref, "scolia.fr", "x1")] }),
    ref,
  );
  assert.deepEqual(findStageReplyRef({ body: `> Répondre à : ${address}` }), ref);
});

test("ignore les e-mails sans référence, dont ceux des voyages", () => {
  assert.equal(
    findStageReplyRef({
      addresses: ["mailer+la-providence@scolia.fr"],
      subject: "Devis autocar",
      body: "Bonjour",
    }),
    null,
  );
});

test("refuse de construire une adresse trop longue", () => {
  assert.equal(stageReplyAddress("mailer@scolia.fr", { ...ref, slug: "a".repeat(60) }), null);
});
