//! Socle 8, lot N4 — traductions des gabarits système et variantes FALC (`08_NOTIFICATIONS.md` §9.7).
//!
//! **Statut : rédigées par ScolIA, pas encore relues par un locuteur** (la conception exige une relecture humaine
//! avant la production ; jamais de traduction automatique à l'exécution). Chaque ligne est versionnée avec la
//! nature (`version` du `NatureAvisDecl`) : changer un texte, c'est monter la version de la nature.
//!
//! Périmètre livré (parcours minimal, §19 N4) : l'absence constatée, le retard, l'absence justifiée et la
//! décision d'assiduité, dans les 9 langues autres que le français ; FALC (français) pour l'absence constatée,
//! le retard et l'absence justifiée. Les autres natures retombent sur le français (`gabarits::rendre`) et leurs
//! traductions s'ajoutent au fil des lots N11 de chaque brique émettrice.
//!
//! Règles vérifiées par l'assemblage (`verifier_traductions`) : mêmes variables que le français dans le corps,
//! variables toutes déclarées, lint de minimisation identique (titre et SMS ≤ C1, corps ≤ C2), enveloppe SMS
//! sans variable de plus de C1, une seule langue par texte.

use super::contrat::NatureAvisDecl;
use super::gabarits::Langue;

/// Les trois textes d'une variante (français du catalogue, traduction ou FALC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variante<'a> {
    pub titre: &'a str,
    pub corps: &'a str,
    pub sms: &'a str,
}

/// Une traduction ou une variante FALC d'une nature.
#[derive(Debug, Clone, Copy)]
pub struct Traduction {
    pub nature: &'static str,
    pub langue: Langue,
    pub falc: bool,
    pub titre: &'static str,
    pub corps: &'static str,
    pub sms: &'static str,
}

const fn t(
    nature: &'static str,
    langue: Langue,
    titre: &'static str,
    corps: &'static str,
    sms: &'static str,
) -> Traduction {
    Traduction {
        nature,
        langue,
        falc: false,
        titre,
        corps,
        sms,
    }
}

const ABS: &str = "vie_scolaire.absence_constatee";
const RET: &str = "vie_scolaire.retard_constate";
const JUS: &str = "vie_scolaire.absence_justifiee";
const DEC: &str = "vie_scolaire.absence_decision";

/// Natures du parcours minimal, traduites (§19 N4).
pub const NATURES_TRADUITES: [&str; 4] = [ABS, RET, JUS, DEC];
/// Natures qui ont une variante FALC en français.
pub const NATURES_FALC: [&str; 3] = [ABS, RET, JUS];

pub const TRADUCTIONS: &[Traduction] = &[
    // ── FALC (français, phrases courtes, une idée par phrase) ──
    Traduction {
        nature: ABS,
        langue: Langue::Fr,
        falc: true,
        titre: "{prenom} était absent(e)",
        corps: "{prenom} n'était pas là le {jour}{periode}. Vous pouvez dire pourquoi. Allez sur le portail famille.",
        sms: "Vie scolaire : un message pour vous sur ScolIA, à propos de {prenom}.",
    },
    Traduction {
        nature: RET,
        langue: Langue::Fr,
        falc: true,
        titre: "{prenom} est arrivé(e) en retard",
        corps: "{prenom} est arrivé(e) en retard le {jour}.",
        sms: "Vie scolaire : un message pour vous sur ScolIA, à propos de {prenom}.",
    },
    Traduction {
        nature: JUS,
        langue: Langue::Fr,
        falc: true,
        titre: "L'absence de {prenom} est acceptée",
        corps: "Le papier d'absence de {prenom} est accepté. Vous n'avez rien à faire.",
        sms: "Vie scolaire : un message pour vous sur ScolIA, à propos de {prenom}.",
    },
    // ── Anglais ──
    t(ABS, Langue::En, "Absence: {prenom}",
      "{prenom} was marked absent at roll call on {jour}{periode}. You can justify this absence from the family portal.",
      "School life: information about {prenom} is waiting for you on ScolIA."),
    t(RET, Langue::En, "{prenom} was late",
      "{prenom} was marked late on {jour}.",
      "School life: information about {prenom} is waiting for you on ScolIA."),
    t(JUS, Langue::En, "Absence of {prenom} justified",
      "The absence note for {prenom} has been accepted.",
      "School life: information about {prenom} is waiting for you on ScolIA."),
    t(DEC, Langue::En, "Decision changed for {prenom}",
      "The decision about the absence of {prenom} on {jour} has changed. Current status: {decision}. Details are in the family portal.",
      "School life: information about {prenom} is waiting for you on ScolIA."),
    // ── Arabe ──
    t(ABS, Langue::Ar, "غياب {prenom}",
      "تم تسجيل غياب {prenom} عند المناداة بتاريخ {jour}{periode}. يمكنك تبرير هذا الغياب من بوابة العائلة.",
      "الحياة المدرسية: هناك معلومة بخصوص {prenom} تنتظرك على ScolIA."),
    t(RET, Langue::Ar, "تأخر {prenom}",
      "تم تسجيل تأخر {prenom} بتاريخ {jour}.",
      "الحياة المدرسية: هناك معلومة بخصوص {prenom} تنتظرك على ScolIA."),
    t(JUS, Langue::Ar, "تم تبرير غياب {prenom}",
      "تم قبول مبرر غياب {prenom}.",
      "الحياة المدرسية: هناك معلومة بخصوص {prenom} تنتظرك على ScolIA."),
    t(DEC, Langue::Ar, "تغيّر قرار بشأن {prenom}",
      "تغيّر القرار المتعلق بغياب {prenom} بتاريخ {jour}. الحالة الآن: {decision}. التفاصيل في بوابة العائلة.",
      "الحياة المدرسية: هناك معلومة بخصوص {prenom} تنتظرك على ScolIA."),
    // ── Espagnol ──
    t(ABS, Langue::Es, "Ausencia de {prenom}",
      "{prenom} figura como ausente en el pase de lista el {jour}{periode}. Puede justificar esta ausencia desde el portal de familias.",
      "Vida escolar: hay información sobre {prenom} esperándole en ScolIA."),
    t(RET, Langue::Es, "Retraso de {prenom}",
      "Se ha registrado un retraso de {prenom} el {jour}.",
      "Vida escolar: hay información sobre {prenom} esperándole en ScolIA."),
    t(JUS, Langue::Es, "Ausencia de {prenom} justificada",
      "Se ha aceptado el justificante de ausencia de {prenom}.",
      "Vida escolar: hay información sobre {prenom} esperándole en ScolIA."),
    t(DEC, Langue::Es, "Decisión modificada para {prenom}",
      "La decisión sobre la ausencia de {prenom} del {jour} ha cambiado. Estado actual: {decision}. Encontrará el detalle en el portal de familias.",
      "Vida escolar: hay información sobre {prenom} esperándole en ScolIA."),
    // ── Portugais ──
    t(ABS, Langue::Pt, "Falta de {prenom}",
      "{prenom} foi registado(a) como ausente na chamada em {jour}{periode}. Pode justificar esta falta no portal das famílias.",
      "Vida escolar: há uma informação sobre {prenom} à sua espera no ScolIA."),
    t(RET, Langue::Pt, "Atraso de {prenom}",
      "Foi registado um atraso de {prenom} em {jour}.",
      "Vida escolar: há uma informação sobre {prenom} à sua espera no ScolIA."),
    t(JUS, Langue::Pt, "Falta de {prenom} justificada",
      "A justificação da falta de {prenom} foi aceite.",
      "Vida escolar: há uma informação sobre {prenom} à sua espera no ScolIA."),
    t(DEC, Langue::Pt, "Decisão alterada para {prenom}",
      "A decisão sobre a falta de {prenom} de {jour} mudou. Estado atual: {decision}. O detalhe está no portal das famílias.",
      "Vida escolar: há uma informação sobre {prenom} à sua espera no ScolIA."),
    // ── Turc ──
    t(ABS, Langue::Tr, "{prenom} devamsızlığı",
      "{prenom}, {jour}{periode} tarihinde yoklamada devamsız yazıldı. Bu devamsızlığı aile portalından mazeretlendirebilirsiniz.",
      "Okul yaşamı: {prenom} ile ilgili bir bilgi ScolIA'da sizi bekliyor."),
    t(RET, Langue::Tr, "{prenom} gecikmesi",
      "{prenom}, {jour} tarihinde geç kaldı olarak kaydedildi.",
      "Okul yaşamı: {prenom} ile ilgili bir bilgi ScolIA'da sizi bekliyor."),
    t(JUS, Langue::Tr, "{prenom} devamsızlığı mazeretli",
      "{prenom} için devamsızlık mazereti kabul edildi.",
      "Okul yaşamı: {prenom} ile ilgili bir bilgi ScolIA'da sizi bekliyor."),
    t(DEC, Langue::Tr, "{prenom} için karar değişti",
      "{prenom} için {jour} tarihli devamsızlık kararı değişti. Güncel durum: {decision}. Ayrıntılar aile portalında.",
      "Okul yaşamı: {prenom} ile ilgili bir bilgi ScolIA'da sizi bekliyor."),
    // ── Roumain ──
    t(ABS, Langue::Ro, "Absență {prenom}",
      "{prenom} a fost notat(ă) absent(ă) la apel pe {jour}{periode}. Puteți motiva această absență din portalul familiei.",
      "Viața școlară: o informație despre {prenom} vă așteaptă pe ScolIA."),
    t(RET, Langue::Ro, "Întârziere {prenom}",
      "{prenom} a fost notat(ă) cu întârziere pe {jour}.",
      "Viața școlară: o informație despre {prenom} vă așteaptă pe ScolIA."),
    t(JUS, Langue::Ro, "Absență motivată pentru {prenom}",
      "Motivarea absenței lui {prenom} a fost acceptată.",
      "Viața școlară: o informație despre {prenom} vă așteaptă pe ScolIA."),
    t(DEC, Langue::Ro, "Decizie modificată pentru {prenom}",
      "Decizia privind absența lui {prenom} din {jour} s-a schimbat. Situația actuală: {decision}. Detaliile sunt în portalul familiei.",
      "Viața școlară: o informație despre {prenom} vă așteaptă pe ScolIA."),
    // ── Ukrainien ──
    t(ABS, Langue::Uk, "Відсутність {prenom}",
      "{prenom} відмічено як відсутнього(ю) на перекличці {jour}{periode}. Ви можете виправдати цю відсутність у порталі для сімей.",
      "Шкільне життя: інформація про {prenom} чекає на вас у ScolIA."),
    t(RET, Langue::Uk, "Запізнення {prenom}",
      "{prenom} відмічено як такого(ю), що запізнився(лась) {jour}.",
      "Шкільне життя: інформація про {prenom} чекає на вас у ScolIA."),
    t(JUS, Langue::Uk, "Відсутність {prenom} виправдано",
      "Довідку про відсутність {prenom} прийнято.",
      "Шкільне життя: інформація про {prenom} чекає на вас у ScolIA."),
    t(DEC, Langue::Uk, "Рішення змінено щодо {prenom}",
      "Рішення щодо відсутності {prenom} за {jour} змінилося. Поточний стан: {decision}. Подробиці — у порталі для сімей.",
      "Шкільне життя: інформація про {prenom} чекає на вас у ScolIA."),
    // ── Russe ──
    t(ABS, Langue::Ru, "Отсутствие {prenom}",
      "{prenom} отмечен(а) как отсутствующий(ая) на перекличке {jour}{periode}. Вы можете оправдать это отсутствие в семейном портале.",
      "Школьная жизнь: информация о {prenom} ждёт вас в ScolIA."),
    t(RET, Langue::Ru, "Опоздание {prenom}",
      "{prenom} отмечен(а) как опоздавший(ая) {jour}.",
      "Школьная жизнь: информация о {prenom} ждёт вас в ScolIA."),
    t(JUS, Langue::Ru, "Отсутствие {prenom} оправдано",
      "Справка об отсутствии {prenom} принята.",
      "Школьная жизнь: информация о {prenom} ждёт вас в ScolIA."),
    t(DEC, Langue::Ru, "Решение изменено для {prenom}",
      "Решение по отсутствию {prenom} за {jour} изменилось. Текущий статус: {decision}. Подробности — в семейном портале.",
      "Школьная жизнь: информация о {prenom} ждёт вас в ScolIA."),
    // ── Chinois simplifié ──
    t(ABS, Langue::Zh, "{prenom}缺勤",
      "{prenom}在{jour}{periode}点名时被记为缺勤。您可以在家长门户中为此次缺勤提交说明。",
      "校园生活：ScolIA上有一条关于{prenom}的信息等待您查看。"),
    t(RET, Langue::Zh, "{prenom}迟到",
      "{prenom}于{jour}被记录为迟到。",
      "校园生活：ScolIA上有一条关于{prenom}的信息等待您查看。"),
    t(JUS, Langue::Zh, "{prenom}的缺勤已获准",
      "{prenom}的缺勤说明已被接受。",
      "校园生活：ScolIA上有一条关于{prenom}的信息等待您查看。"),
    t(DEC, Langue::Zh, "{prenom}的决定已更改",
      "关于{prenom}在{jour}缺勤的决定已更改。当前状态：{decision}。详情请见家长门户。",
      "校园生活：ScolIA上有一条关于{prenom}的信息等待您查看。"),
];

/// Variante d'une nature pour (langue, FALC). Le français non FALC est le gabarit du catalogue, toujours présent.
pub fn variante(n: &NatureAvisDecl, langue: Langue, falc: bool) -> Option<Variante<'_>> {
    if langue == Langue::Fr && !falc {
        let g = &n.gabarit;
        return Some(Variante {
            titre: g.titre,
            corps: g.corps,
            sms: g.sms,
        });
    }
    TRADUCTIONS
        .iter()
        .find(|x| x.nature == n.code && x.langue == langue && x.falc == falc)
        .map(|x| Variante {
            titre: x.titre,
            corps: x.corps,
            sms: x.sms,
        })
}
