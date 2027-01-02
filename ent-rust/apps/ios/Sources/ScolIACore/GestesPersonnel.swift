import Foundation

// Petits gestes du personnel, miroir de `GestesPersonnel.kt` : sorties anticipées du jour, heures de périscolaire,
// remarques sur les repas, faits notés à l'accueil et « informer la famille » d'un passage à l'infirmerie.
// Le serveur juge chaque appel ; on ne décode que ce qui s'affiche.

public struct SortieAnticipee: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let eleveLabel: String
    public let finPrevue: String
    public let finMaintenue: String
    public let peutSortirA: String?
    public let motif: String
    public var id: String { eleveId }
}

public struct HeuresIntervenant: Decodable, Equatable, Identifiable, Sendable {
    public let agentId: String
    public let nom: String
    public let seances: Int
    public let minutes: Int
    public var id: String { agentId }
}

public struct RemarqueRepas: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jour: String
    public let nature: String
    public let texte: String
    public let suite: String?
}

public struct RemarqueRepasBody: Encodable, Equatable, Sendable {
    public let nature: String
    public let texte: String
}

struct SuiteRemarqueBody: Encodable { let suite: String }

public struct FaitAccueil: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let survenuLe: String
    public let texte: String?
}

/// Un passage du jour : ni motif ni soin (l'appli ne les décode pas).
public struct PassageJour: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let heureArrivee: String?
    public let visibleFamille: Bool
    public let familleInformation: String
}

/// Ce que le serveur dit de l'avis qu'on vient de demander : les personnes avisées, ou personne.
public struct AvisFamille: Decodable, Equatable, Sendable {
    public let avises: [String]
    public let personneAAviser: Bool
}

public extension Module {
    static let sortiesAnticipees = Module(id: "sorties_anticipees", titre: "Sorties anticipées", ordre: 71, symbole: "figure.walk")
    static let heuresPeriscolaire = Module(id: "heures_periscolaire", titre: "Heures de périscolaire", ordre: 72, symbole: "clock")
    static let remarquesRepas = Module(id: "remarques_repas", titre: "Remarques sur les repas", ordre: 73, symbole: "text.bubble")
}

public enum GestesPersonnel {
    public static let declarationSorties = DeclarationModule(.sortiesAnticipees) { c in
        c.profil == .personnel && (c.aEtablissement("sorties.gerer") || c.aEtablissement("sorties.controler"))
    }
    public static let declarationHeures = DeclarationModule(.heuresPeriscolaire) { c in
        c.profil == .personnel && c.aEtablissement("periscolaire.gerer")
    }
    public static let declarationRemarques = DeclarationModule(.remarquesRepas) { c in
        c.profil == .personnel && c.aEtablissement("repas.gerer")
    }

    public static func heure(_ h: String?) -> String { h.map { String($0.prefix(5)) } ?? "" }

    public static func detailSortie(_ s: SortieAnticipee) -> String {
        "Fin prévue à \(heure(s.finPrevue)), ramenée à \(heure(s.finMaintenue))" + (s.peutSortirA.map { ". Peut sortir à \(heure($0))" } ?? "")
    }

    /// Début de l'année scolaire en cours (1er septembre), au format `AAAA-MM-JJ` à partir d'un jour au même format.
    public static func debutAnnee(_ jour: String) -> String {
        let p = jour.split(separator: "-").compactMap { Int($0) }
        guard p.count == 3 else { return jour }
        return "\(p[1] >= 9 ? p[0] : p[0] - 1)-09-01"
    }

    public static func detailHeures(_ h: HeuresIntervenant) -> String {
        let reste = h.minutes % 60
        return "\(h.minutes / 60) h \(reste < 10 ? "0" : "")\(reste) (\(h.seances) séance(s))"
    }

    public static func libelleNature(_ n: String) -> String { n == "plainte" ? "Plainte" : "Proposition" }

    /// De 3 à 500 caractères, comme le serveur l'exige.
    public static func remarque(_ nature: String, _ texte: String) -> RemarqueRepasBody? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return (3...500).contains(t.utf16.count) ? RemarqueRepasBody(nature: nature, texte: t) : nil
    }

    public static func libelleInformation(_ p: PassageJour) -> String {
        p.familleInformation == "informee" ? "Famille informée" : "Famille non informée"
    }

    /// Jamais deux fois. Qui peut recevoir l'avis, c'est le serveur qui le décide (`visible_famille` n'y est pour rien).
    public static func peutInformer(_ p: PassageJour) -> Bool { p.familleInformation != "informee" }

    /// La même phrase que sur le web : qui a été avisé, ou qu'il faut prévenir de vive voix.
    public static func compteRenduAvis(_ a: AvisFamille) -> String {
        if !a.avises.isEmpty { return "Avisé(s), sans détail médical : \(a.avises.joined(separator: ", "))." }
        if a.personneAAviser { return "Personne n'a pu être avisé (ni responsable habilité, ni compte de l'élève) : prévenez de vive voix." }
        return "L'avis avait déjà été envoyé."
    }

    public static func intentionRemarque(_ b: RemarqueRepasBody) -> String { "remarque-repas:\(b.nature):\(b.texte)" }

    public static func intentionSuite(_ id: String, _ suite: String) -> String { "remarque-repas-suite:\(id):\(suite)" }

    public static func intentionInformer(_ id: String) -> String { "informer-famille:\(id)" }
}

public extension ApiClient {
    func sortiesAnticipees() async throws -> [SortieAnticipee] { try await get("/vs/sorties/anticipees") }

    func heuresPeriscolaire(du: String, au: String) async throws -> [HeuresIntervenant] {
        try await get("/periscolaire/heures?du=\(q(du))&au=\(q(au))")
    }

    func remarquesRepas(du: String, au: String) async throws -> [RemarqueRepas] {
        try await get("/repas/remarques?du=\(q(du))&au=\(q(au))")
    }

    func noterRemarqueRepas(_ b: RemarqueRepasBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/repas/remarques", corps: try Self.encodeur.encode(b), cle: cle)
    }

    func noterSuiteRemarque(_ id: String, _ suite: String, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(SuiteRemarqueBody(suite: suite.trimmingCharacters(in: .whitespacesAndNewlines)))
        _ = try await envoyer("POST", "/repas/remarques/\(seg(id))/suite", corps: corps, cle: cle)
    }

    func faitsAccueil(_ eleveId: String) async throws -> [FaitAccueil] { try await get("/eleves/\(seg(eleveId))/faits-accueil") }

    func passagesDuJour(_ jour: String) async throws -> [PassageJour] { try await get("/sante/passages?jour=\(q(jour))") }

    func informerFamillePassage(_ id: String, cle: String? = nil) async throws -> AvisFamille {
        try decoder(try await envoyer("POST", "/sante/passages/\(seg(id))/informer-famille", corps: nil, cle: cle))
    }
}
