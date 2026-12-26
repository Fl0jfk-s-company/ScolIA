import Foundation

// Conseils de classe : préparation, décisions, avis sur les vœux (socle 21, lots EVA-08 / EVA-09 / ORI-02), miroir de
// `ConseilClasse.kt`. Personnel qui a le droit `conseils.gerer`. Le serveur décide de tout : qui voit quels élèves (D-022), qui
// peut décider (direction ou professeur principal : `peut_decider`), absences, retards et sanctions « non communiqués » pour qui
// ne les suit pas. Mentions et décisions sont des décisions humaines : l'appli ne propose rien et ne remplit rien à la place du
// conseil. La planification et l'arrêt des périodes restent sur le web. Rien n'est gardé hors ligne.

public struct ConseilClasseVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let classe: String
    public let classeId: String?
    public let periodeLibelle: String
    /// Date `AAAA-MM-JJ`.
    public let jour: String
    /// Heure `HH:MM:SS`.
    public let heure: String
    public let lieu: String
    public let statut: String

    enum CodingKeys: String, CodingKey { case id, classe, classeId, periodeLibelle, jour, heure, lieu, statut }

    public init(id: String, classe: String = "", classeId: String? = nil, periodeLibelle: String = "", jour: String, heure: String = "", lieu: String = "", statut: String = "") {
        self.id = id; self.classe = classe; self.classeId = classeId; self.periodeLibelle = periodeLibelle
        self.jour = jour; self.heure = heure; self.lieu = lieu; self.statut = statut
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        classe = try c.decodeIfPresent(String.self, forKey: .classe) ?? ""
        classeId = try c.decodeIfPresent(String.self, forKey: .classeId)
        periodeLibelle = try c.decodeIfPresent(String.self, forKey: .periodeLibelle) ?? ""
        jour = try c.decode(String.self, forKey: .jour)
        heure = try c.decodeIfPresent(String.self, forKey: .heure) ?? ""
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
    }
}

public struct DecisionConseilVue: Decodable, Equatable, Sendable {
    public let appreciation: String
    public let mention: String?
    public let decisionCode: String?
    public let avisOrientation: String?
    public let decidedAt: String?

    enum CodingKeys: String, CodingKey { case appreciation, mention, decisionCode, avisOrientation, decidedAt }

    public init(appreciation: String = "", mention: String? = nil, decisionCode: String? = nil, avisOrientation: String? = nil, decidedAt: String? = nil) {
        self.appreciation = appreciation; self.mention = mention; self.decisionCode = decisionCode
        self.avisOrientation = avisOrientation; self.decidedAt = decidedAt
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        appreciation = try c.decodeIfPresent(String.self, forKey: .appreciation) ?? ""
        mention = try c.decodeIfPresent(String.self, forKey: .mention)
        decisionCode = try c.decodeIfPresent(String.self, forKey: .decisionCode)
        avisOrientation = try c.decodeIfPresent(String.self, forKey: .avisOrientation)
        decidedAt = try c.decodeIfPresent(String.self, forKey: .decidedAt)
    }
}

public struct VoeuAvisVue: Decodable, Equatable, Identifiable, Sendable {
    public let voeuId: String
    public let avisId: String?
    public let rang: Int
    public let filiereLibelle: String
    /// `favorable`, `reserve`, `defavorable`, ou rien tant que le conseil n'a pas donné son avis.
    public let avis: String?
    public let motivation: String
    public let reponseFamille: String?
    public var id: String { voeuId }

    enum CodingKeys: String, CodingKey { case voeuId, avisId, rang, filiereLibelle, avis, motivation, reponseFamille }

    public init(voeuId: String, avisId: String? = nil, rang: Int = 0, filiereLibelle: String = "", avis: String? = nil, motivation: String = "", reponseFamille: String? = nil) {
        self.voeuId = voeuId; self.avisId = avisId; self.rang = rang; self.filiereLibelle = filiereLibelle
        self.avis = avis; self.motivation = motivation; self.reponseFamille = reponseFamille
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        voeuId = try c.decode(String.self, forKey: .voeuId)
        avisId = try c.decodeIfPresent(String.self, forKey: .avisId)
        rang = try c.decodeIfPresent(Int.self, forKey: .rang) ?? 0
        filiereLibelle = try c.decodeIfPresent(String.self, forKey: .filiereLibelle) ?? ""
        avis = try c.decodeIfPresent(String.self, forKey: .avis)
        motivation = try c.decodeIfPresent(String.self, forKey: .motivation) ?? ""
        reponseFamille = try c.decodeIfPresent(String.self, forKey: .reponseFamille)
    }
}

public struct EleveConseil: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let moyenneGenerale: Double?
    /// Matières avec moyenne mais sans appréciation du professeur.
    public let appreciationsManquantes: [String]
    public let appreciationGenerale: String?
    /// `nil` : non communiqué (l'acteur ne suit pas l'élève en vie scolaire).
    public let absences: Int64?
    public let absencesNonJustifiees: Int64?
    public let retards: Int64?
    /// `nil` : non communiqué (sans `suivi.eleve` sur l'élève).
    public let sanctions: Int64?
    public let decision: DecisionConseilVue?
    public let voeux: [VoeuAvisVue]
    public var id: String { eleveId }

    enum CodingKeys: String, CodingKey {
        case eleveId, nom, prenom, moyenneGenerale, appreciationsManquantes, appreciationGenerale
        case absences, absencesNonJustifiees, retards, sanctions, decision, voeux
    }

    public init(eleveId: String, nom: String, prenom: String = "", moyenneGenerale: Double? = nil, appreciationsManquantes: [String] = [],
                appreciationGenerale: String? = nil, absences: Int64? = nil, absencesNonJustifiees: Int64? = nil, retards: Int64? = nil,
                sanctions: Int64? = nil, decision: DecisionConseilVue? = nil, voeux: [VoeuAvisVue] = []) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.moyenneGenerale = moyenneGenerale
        self.appreciationsManquantes = appreciationsManquantes; self.appreciationGenerale = appreciationGenerale
        self.absences = absences; self.absencesNonJustifiees = absencesNonJustifiees; self.retards = retards
        self.sanctions = sanctions; self.decision = decision; self.voeux = voeux
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom) ?? ""
        moyenneGenerale = try c.decodeIfPresent(Double.self, forKey: .moyenneGenerale)
        appreciationsManquantes = try c.decodeIfPresent([String].self, forKey: .appreciationsManquantes) ?? []
        appreciationGenerale = try c.decodeIfPresent(String.self, forKey: .appreciationGenerale)
        absences = try c.decodeIfPresent(Int64.self, forKey: .absences)
        absencesNonJustifiees = try c.decodeIfPresent(Int64.self, forKey: .absencesNonJustifiees)
        retards = try c.decodeIfPresent(Int64.self, forKey: .retards)
        sanctions = try c.decodeIfPresent(Int64.self, forKey: .sanctions)
        decision = try c.decodeIfPresent(DecisionConseilVue.self, forKey: .decision)
        voeux = try c.decodeIfPresent([VoeuAvisVue].self, forKey: .voeux) ?? []
    }
}

/// `GET /evaluations/conseils/{id}/preparation`.
public struct PreparationConseil: Decodable, Equatable, Sendable {
    public let conseil: ConseilClasseVue
    public let moyenneClasse: Double?
    public let appreciationsManquantes: Int
    public let appreciationsGeneralesManquantes: Int
    /// L'acteur peut saisir les décisions (direction ou professeur principal).
    public let peutDecider: Bool
    public let eleves: [EleveConseil]

    enum CodingKeys: String, CodingKey { case conseil, moyenneClasse, appreciationsManquantes, appreciationsGeneralesManquantes, peutDecider, eleves }

    public init(conseil: ConseilClasseVue, moyenneClasse: Double? = nil, appreciationsManquantes: Int = 0, appreciationsGeneralesManquantes: Int = 0,
                peutDecider: Bool = false, eleves: [EleveConseil] = []) {
        self.conseil = conseil; self.moyenneClasse = moyenneClasse; self.appreciationsManquantes = appreciationsManquantes
        self.appreciationsGeneralesManquantes = appreciationsGeneralesManquantes; self.peutDecider = peutDecider; self.eleves = eleves
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        conseil = try c.decode(ConseilClasseVue.self, forKey: .conseil)
        moyenneClasse = try c.decodeIfPresent(Double.self, forKey: .moyenneClasse)
        appreciationsManquantes = try c.decodeIfPresent(Int.self, forKey: .appreciationsManquantes) ?? 0
        appreciationsGeneralesManquantes = try c.decodeIfPresent(Int.self, forKey: .appreciationsGeneralesManquantes) ?? 0
        peutDecider = try c.decodeIfPresent(Bool.self, forKey: .peutDecider) ?? false
        eleves = try c.decodeIfPresent([EleveConseil].self, forKey: .eleves) ?? []
    }
}

public struct DecisionConseilCorps: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let appreciation: String
    public let mention: String?
    public let decisionCode: String?
    public let avisOrientation: String?

    public init(eleveId: String, appreciation: String, mention: String? = nil, decisionCode: String? = nil, avisOrientation: String? = nil) {
        self.eleveId = eleveId; self.appreciation = appreciation; self.mention = mention
        self.decisionCode = decisionCode; self.avisOrientation = avisOrientation
    }
}

public struct AvisVoeuCorps: Encodable, Equatable, Sendable {
    public let voeuId: String
    public let avis: String
    public let motivation: String

    public init(voeuId: String, avis: String, motivation: String) {
        self.voeuId = voeuId; self.avis = avis; self.motivation = motivation
    }
}

public extension Module {
    static let conseilsClasse = Module(id: "conseilsClasse", titre: "Conseils de classe", ordre: 262, symbole: "person.3")
}

public extension ApiClient {
    func conseilsClasse() async throws -> [ConseilClasseVue] { try await get("/evaluations/conseils") }

    func preparationConseil(_ id: String) async throws -> PreparationConseil { try await get("/evaluations/conseils/\(seg(id))/preparation") }

    func deciderConseil(_ id: String, _ corps: DecisionConseilCorps, cle: String? = nil) async throws -> DecisionConseilVue {
        try decoder(try await envoyer("PUT", "/evaluations/conseils/\(seg(id))/decisions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func avisVoeuConseil(_ id: String, _ corps: AvisVoeuCorps, cle: String? = nil) async throws -> VoeuAvisVue {
        try decoder(try await envoyer("PUT", "/evaluations/conseils/\(seg(id))/avis-voeux", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum ConseilClasse {
    public static let prefixeChemins = "/evaluations/conseils"
    public static let appreciationMax = 2000
    public static let avisOrientationMax = 1000
    public static let motivationMax = 1000

    public static let declaration = DeclarationModule(.conseilsClasse) { c in
        c.profil == .personnel && c.a("conseils.gerer")
    }

    /// Mentions connues du serveur, avec leur libellé. « aucune » n'est pas proposée : ne rien choisir revient au même.
    public static let mentions: [(code: String, libelle: String)] = [
        ("felicitations", "Félicitations"),
        ("complement", "Compliments"),
        ("encouragements", "Encouragements"),
        ("mise_en_garde_travail", "Mise en garde (travail)"),
        ("mise_en_garde_conduite", "Mise en garde (conduite)"),
    ]

    public static let decisions: [(code: String, libelle: String)] = [
        ("passage", "Passage en classe supérieure"),
        ("redoublement", "Redoublement"),
        ("orientation", "Orientation"),
        ("reserve", "Décision réservée"),
    ]

    public static let avis: [(code: String, libelle: String)] = [("favorable", "Favorable"), ("reserve", "Réservé"), ("defavorable", "Défavorable")]

    public static func libelleMention(_ code: String?) -> String? {
        guard let c = code else { return nil }
        if let m = mentions.first(where: { $0.code == c }) { return m.libelle }
        return c == "aucune" ? nil : c
    }

    public static func libelleDecision(_ code: String?) -> String? {
        guard let c = code else { return nil }
        if let d = decisions.first(where: { $0.code == c }) { return d.libelle }
        return c == "aucune" ? nil : c
    }

    public static func libelleAvis(_ code: String?) -> String? {
        guard let c = code else { return nil }
        return avis.first(where: { $0.code == c })?.libelle ?? c
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "planifie": return "Planifié"
        case "tenu": return "Tenu"
        case "annule": return "Annulé"
        default: return s
        }
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func heure(_ h: String) -> String { h.count >= 5 ? String(h.prefix(5)).replacingOccurrences(of: ":", with: "h") : h }

    public static func libelleConseil(_ c: ConseilClasseVue) -> String {
        "\(c.classe) · \(c.periodeLibelle)".trimmingCharacters(in: CharacterSet(charactersIn: " ·"))
    }

    public static func detailConseil(_ c: ConseilClasseVue) -> String {
        let quand = "\(jour(c.jour)) à \(heure(c.heure))".trimmingCharacters(in: .whitespaces)
        return [quand, c.lieu].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Les conseils à venir ou du jour d'abord (par date croissante), puis les passés (du plus récent au plus ancien).
    public static func conseilsTries(_ l: [ConseilClasseVue], aujourdhui: String) -> [ConseilClasseVue] {
        let avenir = l.filter { $0.jour >= aujourdhui }.sorted { ($0.jour, $0.heure) < ($1.jour, $1.heure) }
        let passes = l.filter { $0.jour < aujourdhui }.sorted { ($0.jour, $0.heure) > ($1.jour, $1.heure) }
        return avenir + passes
    }

    /// Nombre écrit à la française, deux décimales (« 12,50 »), sans dépendre de la langue de l'appareil.
    public static func nombre(_ v: Double) -> String { String(format: "%.2f", v).replacingOccurrences(of: ".", with: ",") }

    public static func libelleMoyenne(_ v: Double?) -> String { v.map { "\(nombre($0)) / 20" } ?? "Pas de moyenne" }

    public static func nomEleve(_ e: EleveConseil) -> String { [e.nom, e.prenom].filter { !$0.isEmpty }.joined(separator: " ") }

    public static func libelleVieScolaire(_ e: EleveConseil) -> String? {
        var morceaux: [String] = []
        if let a = e.absences {
            let nj = e.absencesNonJustifiees.map { ", dont \($0) non justifiée\($0 > 1 ? "s" : "")" } ?? ""
            morceaux.append("\(a) absence\(a > 1 ? "s" : "")\(nj)")
        }
        if let r = e.retards { morceaux.append("\(r) retard\(r > 1 ? "s" : "")") }
        if let s = e.sanctions { morceaux.append("\(s) sanction\(s > 1 ? "s" : "")") }
        return morceaux.isEmpty ? nil : morceaux.joined(separator: " · ")
    }

    public static func aDecision(_ e: EleveConseil) -> Bool { e.decision != nil }

    /// Affichage seulement : le serveur refuse un conseil annulé, et toute retouche d'une décision d'un conseil tenu.
    public static func peutSaisirDecision(_ c: ConseilClasseVue, peutDecider: Bool, _ e: EleveConseil) -> Bool {
        peutDonnerAvis(c, peutDecider: peutDecider) && !(c.statut == "tenu" && e.decision?.decidedAt != nil)
    }

    public static func peutDonnerAvis(_ c: ConseilClasseVue, peutDecider: Bool) -> Bool { peutDecider && c.statut != "annule" }

    /// « 12 décisions sur 28 ».
    public static func progression(_ p: PreparationConseil) -> String {
        let n = p.eleves.filter { aDecision($0) }.count
        return "\(n) décision\(n > 1 ? "s" : "") sur \(p.eleves.count)"
    }

    /// Alertes du serveur à montrer en tête : appréciations manquantes (EVA-06).
    public static func alertes(_ p: PreparationConseil) -> [String] {
        var a: [String] = []
        let m = p.appreciationsManquantes
        if m > 0 { a.append("\(m) appréciation\(m > 1 ? "s" : "") de matière manquante\(m > 1 ? "s" : "")") }
        let g = p.appreciationsGeneralesManquantes
        if g > 0 { a.append("\(g) appréciation\(g > 1 ? "s" : "") générale\(g > 1 ? "s" : "") manquante\(g > 1 ? "s" : "")") }
        return a
    }

    /// Résumé de la décision déjà prise, ou `nil` s'il n'y en a pas.
    public static func libelleDecisionPrise(_ d: DecisionConseilVue?) -> String? {
        guard let d else { return nil }
        let t = [libelleDecision(d.decisionCode), libelleMention(d.mention)].compactMap { $0 }.joined(separator: " · ")
        return t.isEmpty ? "Appréciation enregistrée" : t
    }

    private static func texteValide(_ t: String) -> Bool {
        !t.unicodeScalars.contains { $0.properties.generalCategory == .control && $0 != "\n" }
    }

    /// Corps d'une décision. `nil` si la saisie dépasse les limites du serveur : le bouton reste inactif. Mention et décision ne
    /// sont jamais préremplies : sans choix explicite, rien n'est envoyé. Une appréciation vide est permise (le serveur l'accepte).
    public static func corpsDecision(eleveId: String, appreciation: String, mention: String?, decision: String?, avisOrientation: String) -> DecisionConseilCorps? {
        let a = appreciation.trimmingCharacters(in: .whitespacesAndNewlines)
        let o = avisOrientation.trimmingCharacters(in: .whitespacesAndNewlines)
        if a.count > appreciationMax || o.count > avisOrientationMax { return nil }
        if !texteValide(a) || !texteValide(o) { return nil }
        if let m = mention, !mentions.contains(where: { $0.code == m }) { return nil }
        if let d = decision, !decisions.contains(where: { $0.code == d }) { return nil }
        if a.isEmpty && mention == nil && decision == nil && o.isEmpty { return nil }
        return DecisionConseilCorps(eleveId: eleveId, appreciation: a, mention: mention, decisionCode: decision, avisOrientation: o.isEmpty ? nil : o)
    }

    /// Corps d'un avis sur un vœu. `nil` sans avis choisi ou si la motivation dépasse la limite.
    public static func corpsAvisVoeu(voeuId: String, avis choix: String?, motivation: String) -> AvisVoeuCorps? {
        let m = motivation.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let a = choix, avis.contains(where: { $0.code == a }), m.count <= motivationMax, texteValide(m) else { return nil }
        return AvisVoeuCorps(voeuId: voeuId, avis: a, motivation: m)
    }

    public static func intentionDecision(_ conseilId: String, _ eleveId: String) -> String { "conseil-decision:\(conseilId):\(eleveId)" }

    public static func intentionAvis(_ conseilId: String, _ voeuId: String) -> String { "conseil-avis:\(conseilId):\(voeuId)" }
}
