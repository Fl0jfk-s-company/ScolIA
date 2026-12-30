import Foundation

/// Mes absences (absences du personnel, socle 15, lot A12) : logique d'écran pure, miroir de `AbsencesPersonnel.kt`.
/// Aucune règle métier ici : le serveur juge (droit, état, dates, chevauchements, circuit). Ce fichier lit les saisies de
/// l'agent (`JJ/MM/AAAA`, `HH:MM`), refuse tout de suite ce que le serveur refuserait, et dit les états en clair.
public extension Module {
    static let mesAbsences = Module(id: "mesAbsences", titre: "Mes absences", ordre: 131, symbole: "calendar.badge.clock")
    static let absencesEquipe = Module(id: "absencesEquipe", titre: "Absences de l'équipe", ordre: 132, symbole: "person.2.badge.gearshape")
}

public enum AbsencesPersonnel {
    /// Mes absences : tout agent déclare la sienne, sans droit particulier ; le serveur refuse (403) qui n'a pas d'engagement en cours.
    public static let declarationMesAbsences = DeclarationModule(.mesAbsences) { c in c.profil == .personnel }

    /// Qui est absent, et la file du valideur : droits du socle 15 ; le serveur filtre (confidentialité renforcée) et refuse (403) le reste.
    public static let declarationEquipe = DeclarationModule(.absencesEquipe, priorite: 8) { c in
        c.profil == .personnel
            && (c.a("personnels.absences.valider") || c.a("personnels.absences.lire_organisation") || c.a("personnels.absences.lire_nature"))
    }

    public static let texteMax = 200

    /// Message après une erreur de transport : la réponse a pu se perdre **après** l'enregistrement.
    public static let messageCoupure = "La connexion a échoué : l'absence n'est peut-être pas partie. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois)."

    /// La reprise anticipée ne rétablit rien d'elle-même (le serveur le signale à la direction).
    public static let avisReprise = "Les cours déjà annulés ou confiés à un collègue le restent : demandez à la direction de les rétablir."

    /// Fuseau d'affichage : jour de l'établissement (heure de Paris, §15 du socle 15).
    public static let fuseau = TimeZone(identifier: "Europe/Paris")!

    private static var calendrier: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = fuseau
        return c
    }

    /// Saisie d'un formulaire de déclaration, telle que tapée.
    public struct Saisie: Equatable, Sendable {
        public var debut: String
        public var fin: String
        public var heureDebut: String
        public var heureFin: String
        public var natureCode: String?
        public var texteLibre: String
        public var finProvisoire: Bool

        public init(debut: String, fin: String, heureDebut: String = "", heureFin: String = "", natureCode: String? = nil,
                    texteLibre: String = "", finProvisoire: Bool = false) {
            self.debut = debut
            self.fin = fin
            self.heureDebut = heureDebut
            self.heureFin = heureFin
            self.natureCode = natureCode
            self.texteLibre = texteLibre
            self.finProvisoire = finProvisoire
        }
    }

    private static func chiffres(_ s: Substring) -> Bool { !s.isEmpty && s.allSatisfy { $0.isASCII && $0.isNumber } }

    /// `05/12/2026` (ou `5/12/2026`) → `2026-12-05` ; `nil` : illisible ou inexistant (année sur quatre chiffres).
    public static func jourDepuisSaisie(_ saisie: String) -> String? {
        let p = saisie.trimmingCharacters(in: .whitespaces).split(separator: "/", omittingEmptySubsequences: false)
        guard p.count == 3, (1...2).contains(p[0].count), (1...2).contains(p[1].count), p[2].count == 4,
              p.allSatisfy({ chiffres($0) }), let j = Int(p[0]), let m = Int(p[1]), let a = Int(p[2]) else { return nil }
        let c = DateComponents(calendar: calendrier, timeZone: fuseau, year: a, month: m, day: j)
        guard let d = calendrier.date(from: c) else { return nil }
        let r = calendrier.dateComponents([.year, .month, .day], from: d)
        guard r.year == a, r.month == m, r.day == j else { return nil } // 31/02 ne devient pas 03/03
        return String(format: "%04d-%02d-%02d", a, m, j)
    }

    /// `8:30`, `08h30`, `08:30` → `08:30:00` ; `nil` : illisible.
    public static func heureDepuisSaisie(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespaces).lowercased().replacingOccurrences(of: "h", with: ":")
        let p = t.split(separator: ":", omittingEmptySubsequences: false)
        guard p.count == 2, (1...2).contains(p[0].count), p[1].count == 2, p.allSatisfy({ chiffres($0) }),
              let h = Int(p[0]), let m = Int(p[1]), (0...23).contains(h), (0...59).contains(m) else { return nil }
        return String(format: "%02d:%02d:00", h, m)
    }

    /// Texte tel que le serveur le recevra : une seule ligne, caractères de contrôle changés en espace.
    public static func net(_ s: String) -> String {
        var sortie = String.UnicodeScalarView()
        for u in s.unicodeScalars { sortie.append(u.properties.generalCategory == .control ? " " : u) }
        return String(sortie).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Longueur comptée comme le serveur (scalaires Unicode, pas graphèmes).
    private static func longueur(_ s: String) -> Int { net(s).unicodeScalars.count }

    /// Premier défaut de la saisie, dit simplement ; `nil` : recevable (le serveur reste juge).
    public static func erreur(_ s: Saisie, natures: [NatureAbsence]) -> String? {
        guard let d = jourDepuisSaisie(s.debut) else { return "Premier jour d'absence : écrivez-le comme 05/12/2026." }
        guard let f = jourDepuisSaisie(s.fin) else { return "Dernier jour d'absence : écrivez-le comme 05/12/2026." }
        if f < d { return "Le dernier jour ne peut pas précéder le premier." }
        let hd = !s.heureDebut.trimmingCharacters(in: .whitespaces).isEmpty
        let hf = !s.heureFin.trimmingCharacters(in: .whitespaces).isEmpty
        if hd != hf { return "Indiquez les deux heures (début et fin), ou aucune pour une journée entière." }
        if hd {
            guard let a = heureDepuisSaisie(s.heureDebut) else { return "Heure de début : écrivez-la comme 08:30." }
            guard let b = heureDepuisSaisie(s.heureFin) else { return "Heure de fin : écrivez-la comme 12:00." }
            if d == f && b <= a { return "Le même jour, la fin doit suivre le début." }
        }
        let libre = net(s.texteLibre)
        if !libre.isEmpty {
            guard let n = natures.first(where: { $0.code == s.natureCode }), n.texteLibrePermis else {
                return "Pas de précision écrite pour ce motif : choisissez-en un autre ou laissez vide."
            }
            if longueur(libre) > texteMax { return "Précision : \(texteMax) caractères au plus." }
        }
        return nil
    }

    /// Corps de `POST /personnels/absences` ; suppose `erreur` nulle.
    public static func corps(_ s: Saisie) -> DeclarerAbsenceBody {
        let libre = net(s.texteLibre)
        let heures = !s.heureDebut.trimmingCharacters(in: .whitespaces).isEmpty && !s.heureFin.trimmingCharacters(in: .whitespaces).isEmpty
        return DeclarerAbsenceBody(
            natureCode: (s.natureCode?.isEmpty ?? true) ? nil : s.natureCode,
            debut: jourDepuisSaisie(s.debut) ?? "",
            fin: jourDepuisSaisie(s.fin) ?? "",
            heureDebut: heures ? heureDepuisSaisie(s.heureDebut) : nil,
            heureFin: heures ? heureDepuisSaisie(s.heureFin) : nil,
            texteLibre: libre.isEmpty ? nil : libre,
            finProvisoire: s.finProvisoire)
    }

    /// Intention d'écriture (clé d'idempotence gardée après un échec incertain) : le même contenu, la même intention.
    public static func intention(_ c: DeclarerAbsenceBody) -> String {
        ["absence", c.natureCode ?? "", c.debut, c.fin, c.heureDebut ?? "", c.heureFin ?? "", c.texteLibre ?? "", String(c.finProvisoire)]
            .joined(separator: "\u{1F}")
    }

    public static func intentionChangerFin(_ action: String, _ id: String, _ c: ChangerFinAbsenceBody) -> String {
        [action, id, c.fin, c.heureFin ?? ""].joined(separator: "\u{1F}")
    }

    /// Corps de prolongation ou de reprise anticipée ; `nil` si la date est illisible.
    public static func corpsFin(_ saisie: String) -> ChangerFinAbsenceBody? {
        jourDepuisSaisie(saisie).map { ChangerFinAbsenceBody(fin: $0) }
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "signalee": return "Signalée par un collègue : à confirmer"
        case "declaree": return "Déclarée, en attente de la direction"
        case "en_instruction": return "En cours d'examen"
        case "validee": return "Validée"
        case "refusee": return "Refusée par la direction"
        case "prise_en_compte": return "Prise en compte"
        case "decision_employeur": return "En attente de la décision de l'employeur"
        case "contestee": return "Contestée"
        case "traitee": return "Traitée"
        case "close": return "Terminée"
        case "annulee": return "Annulée"
        default: return "État inconnu"
        }
    }

    /// États où l'agent peut encore prolonger ou écourter (table `modifier` du serveur).
    private static let etatsModifiables: Set<String> = ["signalee", "declaree", "en_instruction", "validee", "prise_en_compte", "decision_employeur", "traitee"]

    /// Instant d'un `DateTime<Utc>` du serveur (avec ou sans fraction de seconde).
    public static func instant(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        if let d = f.date(from: iso) { return d }
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f.date(from: iso)
    }

    /// L'agent annule la sienne **avant son début** (le serveur juge l'heure : ici, simple aide d'affichage).
    public static func peutAnnuler(_ a: AbsencePersonnel, maintenant: Date = Date()) -> Bool {
        (etatsModifiables.union(["refusee", "contestee"])).contains(a.etat) && (instant(a.debut).map { $0 > maintenant } ?? false)
    }

    public static func peutChangerFin(_ a: AbsencePersonnel, maintenant: Date = Date()) -> Bool {
        etatsModifiables.contains(a.etat) && (instant(a.fin).map { $0 > maintenant } ?? true)
    }

    public static func peutConfirmer(_ a: AbsencePersonnel) -> Bool { a.etat == "signalee" }

    /// Absence en cours ou à venir (les autres vont dans « Passées »).
    public static func estAVenir(_ a: AbsencePersonnel, maintenant: Date = Date()) -> Bool {
        a.etat != "annulee" && (instant(a.fin).map { $0 > maintenant } ?? true)
    }

    private static func jourFr(_ d: Date) -> String {
        let c = calendrier.dateComponents([.year, .month, .day], from: d)
        return String(format: "%02d/%02d/%04d", c.day ?? 0, c.month ?? 0, c.year ?? 0)
    }

    private static func heureFr(_ d: Date) -> String {
        let c = calendrier.dateComponents([.hour, .minute], from: d)
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    private static func estMinuit(_ d: Date) -> Bool {
        let c = calendrier.dateComponents([.hour, .minute, .second], from: d)
        return c.hour == 0 && c.minute == 0 && c.second == 0
    }

    /// Dernier jour réellement absent : la fin du serveur est **exclusive** (minuit du lendemain pour une journée entière).
    private static func dernierJour(_ fin: Date) -> Date {
        estMinuit(fin) ? (calendrier.date(byAdding: .day, value: -1, to: fin) ?? fin) : fin
    }

    /// La période en clair, en jour de l'établissement :
    /// `Du 05/12/2026 au 07/12/2026`, `Le 05/12/2026`, `Le 05/12/2026, de 08:30 à 12:00`.
    public static func periode(_ a: AbsencePersonnel) -> String { periode(debut: a.debut, fin: a.fin, finProvisoire: a.finProvisoire) }

    public static func periode(debut: String, fin: String, finProvisoire: Bool = false) -> String {
        guard let d = instant(debut), let f = instant(fin) else { return "Dates inconnues" }
        let jourEntier = estMinuit(d) && estMinuit(f)
        let j1 = jourFr(d)
        let j2 = jourFr(dernierJour(f))
        let suite = finProvisoire ? " (fin provisoire)" : ""
        if jourEntier && j1 == j2 { return "Le \(j1)\(suite)" }
        if jourEntier { return "Du \(j1) au \(j2)\(suite)" }
        if j1 == jourFr(f) { return "Le \(j1), de \(heureFr(d)) à \(heureFr(f))\(suite)" }
        return "Du \(j1) à \(heureFr(d)) au \(j2) à \(heureFr(f))\(suite)"
    }

    /// Dernier jour réellement absent, au format de saisie (pré-remplit « prolonger » / « reprendre plus tôt »).
    public static func dernierJourSaisie(_ a: AbsencePersonnel) -> String {
        guard let f = instant(a.fin) else { return "" }
        return jourFr(dernierJour(f))
    }

    /// Résumé court d'une absence pour une ligne de liste.
    public static func titre(_ a: AbsencePersonnel) -> String {
        if let n = a.natureLibelle, !n.isEmpty { return n }
        return "Absence"
    }

    // MARK: Absences de l'équipe (direction, valideurs, vie scolaire)

    public static let noteMax = 1000

    /// Jour de l'établissement (Paris) au format `AAAA-MM-JJ`.
    public static func aujourdhui(maintenant: Date = Date()) -> String {
        let c = calendrier.dateComponents([.year, .month, .day], from: maintenant)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    /// Jour suivant ou précédent d'un `AAAA-MM-JJ` ; `nil` si illisible.
    public static func jourDecale(_ iso: String, _ jours: Int) -> String? {
        let p = iso.split(separator: "-", omittingEmptySubsequences: false)
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2, p.allSatisfy({ chiffres($0) }),
              let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]),
              let d = calendrier.date(from: DateComponents(calendar: calendrier, timeZone: fuseau, year: a, month: m, day: j)),
              let r = calendrier.date(byAdding: .day, value: jours, to: d) else { return nil }
        return aujourdhui(maintenant: r)
    }

    /// Le jour en clair (`lundi 07/12/2026`) pour l'en-tête de la liste.
    public static func jourLisible(_ iso: String) -> String {
        guard let fr = jourDepuisSaisie(String(iso.split(separator: "-").reversed().joined(separator: "/"))),
              fr == iso,
              let d = instant("\(iso)T12:00:00Z") else { return iso }
        var cal = calendrier
        cal.locale = Locale(identifier: "fr_FR")
        let noms = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"]
        let jour = noms[(cal.component(.weekday, from: d) - 1 + 7) % 7]
        return "\(jour) \(jourFr(d))"
    }

    /// Une ligne de « qui est absent » : le nom, la période, et « à confirmer » tant que l'agent n'a pas confirmé.
    public static func ligneEquipe(_ a: AbsenceOrganisation) -> String {
        let nom = (a.agentLabel?.trimmingCharacters(in: .whitespaces)).flatMap { $0.isEmpty ? nil : $0 } ?? "Un agent"
        return nom + " · " + periode(debut: a.debut, fin: a.fin) + (a.confirmee ? "" : " · à confirmer")
    }

    /// L'absence attend une décision du valideur (états `declaree` et `en_instruction`).
    public static func peutDecider(_ a: AbsencePersonnel) -> Bool { a.etat == "declaree" || a.etat == "en_instruction" }

    /// Note de refus : facultative, 1 000 caractères au plus. `nil` : recevable.
    public static func erreurNote(_ note: String) -> String? {
        longueur(note) > noteMax ? "Note : \(noteMax) caractères au plus." : nil
    }

    public static func noteOuNil(_ note: String) -> String? {
        let n = net(note)
        return n.isEmpty ? nil : n
    }

    public static func intentionDecision(_ action: String, _ id: String, _ note: String? = nil) -> String {
        [action, id, note ?? ""].joined(separator: "\u{1F}")
    }
}

// MARK: Mes absences (absences du personnel, socle 15)
// Source : `ent-types/src/absences_personnels.rs` (`DeclarerAbsenceBody`, `AbsenceDto`, `NatureDto`, `DeclarationDto`).

/// Une nature d'absence proposée à l'agent pour son engagement (liste courte, dans ses mots).
public struct NatureAbsence: Codable, Identifiable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let famille: String
    /// Le texte libre est permis pour cette nature (jamais pour une nature sensible).
    public let texteLibrePermis: Bool
    public let pieceAttendue: String
    public var id: String { code }

    public init(code: String, libelle: String, famille: String = "", texteLibrePermis: Bool = false, pieceAttendue: String = "") {
        self.code = code
        self.libelle = libelle
        self.famille = famille
        self.texteLibrePermis = texteLibrePermis
        self.pieceAttendue = pieceAttendue
    }
}

/// Corps de `POST /personnels/absences` : l'agent connecté déclare sa propre absence (dates inclusives).
public struct DeclarerAbsenceBody: Codable, Equatable, Sendable {
    public let natureCode: String?
    /// `AAAA-MM-JJ`, jour de l'établissement.
    public let debut: String
    public let fin: String
    /// `HH:MM:SS` ; sans heures : journée entière.
    public let heureDebut: String?
    public let heureFin: String?
    public let texteLibre: String?
    /// « Je prolongerai » : la fin est une estimation.
    public let finProvisoire: Bool

    public init(natureCode: String? = nil, debut: String, fin: String, heureDebut: String? = nil, heureFin: String? = nil,
                texteLibre: String? = nil, finProvisoire: Bool = false) {
        self.natureCode = natureCode
        self.debut = debut
        self.fin = fin
        self.heureDebut = heureDebut
        self.heureFin = heureFin
        self.texteLibre = texteLibre
        self.finProvisoire = finProvisoire
    }
}

/// Une absence vue par l'agent lui-même (cercle RH).
public struct AbsencePersonnel: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let agentId: String?
    /// Nom de l'agent (lu par la direction et les valideurs ; l'agent se reconnaît).
    public let agentLabel: String?
    /// `signalee`, `declaree`, `en_instruction`, `validee`, `refusee`, `annulee`…
    public let etat: String
    public let debut: String
    public let fin: String
    public let finProvisoire: Bool
    public let natureCode: String?
    public let natureLibelle: String?
    public let texteLibre: String?
    /// `interne` : la direction décide ; `externe` : l'employeur décide.
    public let decision: String
    public let confirmeePar: String?

    public init(id: String, agentId: String? = nil, agentLabel: String? = nil, etat: String, debut: String, fin: String, finProvisoire: Bool = false,
                natureCode: String? = nil, natureLibelle: String? = nil, texteLibre: String? = nil,
                decision: String = "interne", confirmeePar: String? = nil) {
        self.id = id
        self.agentId = agentId
        self.agentLabel = agentLabel
        self.etat = etat
        self.debut = debut
        self.fin = fin
        self.finProvisoire = finProvisoire
        self.natureCode = natureCode
        self.natureLibelle = natureLibelle
        self.texteLibre = texteLibre
        self.decision = decision
        self.confirmeePar = confirmeePar
    }

    // Décodage tolérant : seuls `id`, `etat`, `debut` et `fin` sont indispensables.
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        agentId = try c.decodeIfPresent(String.self, forKey: .agentId)
        agentLabel = try c.decodeIfPresent(String.self, forKey: .agentLabel)
        etat = try c.decode(String.self, forKey: .etat)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        finProvisoire = try c.decodeIfPresent(Bool.self, forKey: .finProvisoire) ?? false
        natureCode = try c.decodeIfPresent(String.self, forKey: .natureCode)
        natureLibelle = try c.decodeIfPresent(String.self, forKey: .natureLibelle)
        texteLibre = try c.decodeIfPresent(String.self, forKey: .texteLibre)
        decision = try c.decodeIfPresent(String.self, forKey: .decision) ?? "interne"
        confirmeePar = try c.decodeIfPresent(String.self, forKey: .confirmeePar)
    }
}

/// Réponse d'une déclaration : une absence par engagement touché, et les chevauchements à confirmer.
public struct DeclarationAbsence: Codable, Equatable, Sendable {
    public let absences: [AbsencePersonnel]
    public let chevauchements: [String]

    public init(absences: [AbsencePersonnel] = [], chevauchements: [String] = []) {
        self.absences = absences
        self.chevauchements = chevauchements
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        absences = try c.decodeIfPresent([AbsencePersonnel].self, forKey: .absences) ?? []
        chevauchements = try c.decodeIfPresent([String].self, forKey: .chevauchements) ?? []
    }
}

/// Corps de `POST /personnels/absences/{id}/prolonger` ou `/ecourter` : nouvelle dernière journée (inclusive).
public struct ChangerFinAbsenceBody: Codable, Equatable, Sendable {
    public let fin: String
    public let heureFin: String?
    public init(fin: String, heureFin: String? = nil) {
        self.fin = fin
        self.heureFin = heureFin
    }
}

/// Corps de `POST /personnels/absences/{id}/confirmer` : l'agent confirme une absence signalée et précise la nature.
public struct ConfirmerAbsenceBody: Codable, Equatable, Sendable {
    public let natureCode: String?
    public init(natureCode: String? = nil) { self.natureCode = natureCode }
}

/// Corps des décisions (`valider`, `refuser`) : tous les champs sont facultatifs.
public struct DecisionAbsenceBody: Codable, Equatable, Sendable {
    public let raisonCode: String?
    /// Note de 1 000 caractères, visible des seuls instructeurs.
    public let note: String?
    public init(raisonCode: String? = nil, note: String? = nil) {
        self.raisonCode = raisonCode
        self.note = note
    }
}

/// Une absence vue par ceux qui organisent la journée (R-AP3) : **aucune nature**, aucun motif, aucun traitement.
public struct AbsenceOrganisation: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let agentId: String?
    public let agentLabel: String?
    public let debut: String
    public let fin: String
    /// `false` : signalée seulement, à ne pas annoncer à l'extérieur (R-AP46).
    public let confirmee: Bool

    public init(id: String, agentId: String? = nil, agentLabel: String? = nil, debut: String, fin: String, confirmee: Bool = true) {
        self.id = id
        self.agentId = agentId
        self.agentLabel = agentLabel
        self.debut = debut
        self.fin = fin
        self.confirmee = confirmee
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        agentId = try c.decodeIfPresent(String.self, forKey: .agentId)
        agentLabel = try c.decodeIfPresent(String.self, forKey: .agentLabel)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        confirmee = try c.decodeIfPresent(Bool.self, forKey: .confirmee) ?? true
    }
}

public extension ApiClient {
    // MARK: Mes absences (absences du personnel, socle 15)

    /// Natures proposées à l'agent connecté pour son engagement.
    func naturesAbsence() async throws -> [NatureAbsence] { try await get("/personnels/absences/natures") }

    /// Mes absences (cercle RH : la nature y figure si j'ai le droit de la lire).
    func mesAbsencesPersonnel() async throws -> [AbsencePersonnel] { try await get("/personnels/absences/moi") }

    /// 201 : une absence par engagement touché ; les chevauchements sont une proposition, jamais un blocage.
    func declarerAbsence(_ body: DeclarerAbsenceBody, cle: String? = nil) async throws -> DeclarationAbsence {
        try decoder(try await envoyer("POST", "/personnels/absences", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// « Saisie par erreur » ou « n'a pas eu lieu » : rien n'est supprimé, l'absence passe à `annulee`.
    func annulerAbsence(_ id: String, cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/annuler", corps: Data("{}".utf8), cle: cle))
    }

    /// « Je prolonge » : nouvelle dernière journée, plus tard que l'ancienne.
    func prolongerAbsence(_ id: String, _ body: ChangerFinAbsenceBody, cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/prolonger", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// « Je reprends plus tôt » : nouvelle dernière journée, plus tôt que l'ancienne.
    func ecourterAbsence(_ id: String, _ body: ChangerFinAbsenceBody, cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/ecourter", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// L'agent confirme une absence signalée par un collègue (et peut en préciser la nature).
    func confirmerAbsence(_ id: String, _ body: ConfirmerAbsenceBody = ConfirmerAbsenceBody(), cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/confirmer", corps: try Self.encodeur.encode(body), cle: cle))
    }

    // MARK: Absences de l'équipe (direction, valideurs, vie scolaire : socle 15)

    /// Qui est absent sur la période (92 jours au plus) : aucune nature, aucun motif (R-AP3).
    func absencesEquipe(du: String, au: String) async throws -> [AbsenceOrganisation] {
        try await get("/personnels/absences/organisation?du=\(q(du))&au=\(q(au))")
    }

    /// File du valideur : absences déclarées ou en instruction (jamais la sienne, R-AP10).
    func absencesAValider() async throws -> [AbsencePersonnel] { try await get("/personnels/absences/a-valider") }

    /// Valide : le traitement est celui que la nature impose ou son défaut ; le circuit externe prend en compte.
    func validerAbsence(_ id: String, cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/valider", corps: Data("{}".utf8), cle: cle))
    }

    /// Refuse (impossible pour une nature non discrétionnaire ou quand l'employeur décide : 409 lu proprement).
    func refuserAbsence(_ id: String, note: String? = nil, cle: String? = nil) async throws -> AbsencePersonnel {
        try decoder(try await envoyer("POST", "/personnels/absences/\(seg(id))/refuser", corps: try Self.encodeur.encode(DecisionAbsenceBody(note: note)), cle: cle))
    }
}

// MARK: Remplacements qu'on me propose (socle 15, ABP-158)

public struct SeanceARemplacer: Codable, Equatable, Sendable {
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let classe: String
    public let matiereLibelle: String
    public let salle: String?
}

public struct Sollicitation: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let etat: String
    public let accuseLe: String?
    public let seance: SeanceARemplacer?
    public let message: String
    public init(id: String, etat: String, accuseLe: String? = nil, seance: SeanceARemplacer? = nil, message: String) {
        self.id = id; self.etat = etat; self.accuseLe = accuseLe; self.seance = seance; self.message = message
    }
}

public enum Sollicitations {
    /// Motifs légitimes codés, jamais un texte libre.
    public static let motifs: [(code: String, libelle: String)] = [("absent", "Je serai absent(e)"), ("autre_service", "Autre service à cette heure"), ("delai", "Prévenu(e) trop tard"), ("autre", "Autre raison")]

    /// Ce qui attend encore un geste : une proposition ouverte, ou une désignation pas encore accusée.
    public static func aTraiter(_ l: [Sollicitation]) -> [Sollicitation] { l.filter { $0.etat == "envoyee" || ($0.etat == "designee" && $0.accuseLe == nil) } }
}

public extension ApiClient {
    func mesSollicitations() async throws -> [Sollicitation] { try await get("/personnels/absences/mes-sollicitations") }

    func accepterSollicitation(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/personnels/absences/sollicitations/\(seg(id))/accepter", corps: Data("{}".utf8), cle: cle)
    }

    func refuserSollicitation(_ id: String, motif: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/personnels/absences/sollicitations/\(seg(id))/refuser",
                              corps: try Self.encodeur.encode(["refus_code": motif]), cle: cle)
    }

    func accuserSollicitation(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/personnels/absences/sollicitations/\(seg(id))/accuser", corps: Data("{}".utf8), cle: cle)
    }
}
