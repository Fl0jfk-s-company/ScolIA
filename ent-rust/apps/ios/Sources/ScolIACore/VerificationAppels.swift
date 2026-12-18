import Foundation

// Vérification des appels du jour, côté vie scolaire (socle 12, mobile), miroir de `VerificationAppels.kt`. Sources :
// `ent-types/src/vie_scolaire.rs`, `ent-api/src/vie_scolaire.rs` (`GET /vs/verification-appels`, `POST /vs/appels/relancer`).
// Droit `appel.verifier` (établissement). La relance envoie un message au professeur : après confirmation. Aucun cache hors ligne.

public struct SeanceSansAppel: Decodable, Equatable, Identifiable, Sendable {
    public let creneauId: String
    public let classe: String
    public let matiere: String
    public let heureDebut: String
    public let heureFin: String
    /// `non_fait` ou `non_clos`.
    public let etat: String
    public let minutesDepuisDebut: Int
    public let nbRelances: Int
    public var id: String { creneauId }
    public init(creneauId: String, classe: String, matiere: String, heureDebut: String, heureFin: String, etat: String, minutesDepuisDebut: Int = 0, nbRelances: Int = 0) {
        self.creneauId = creneauId; self.classe = classe; self.matiere = matiere; self.heureDebut = heureDebut; self.heureFin = heureFin
        self.etat = etat; self.minutesDepuisDebut = minutesDepuisDebut; self.nbRelances = nbRelances
    }
}

public struct IncoherenceAppel: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let jour: String
    /// `absent_puis_present` ou `present_malgre_declaration`.
    public let kind: String
    public let detail: String
    public var id: String { "\(eleveId)|\(kind)" }
}

public struct VerificationAppelsJour: Decodable, Equatable, Sendable {
    public let jour: String
    public let heureLocale: String
    public let delaiMinutes: Int
    public let seancesSansAppel: [SeanceSansAppel]
    public let incoherences: [IncoherenceAppel]
    public init(jour: String, heureLocale: String, delaiMinutes: Int, seancesSansAppel: [SeanceSansAppel] = [], incoherences: [IncoherenceAppel] = []) {
        self.jour = jour; self.heureLocale = heureLocale; self.delaiMinutes = delaiMinutes
        self.seancesSansAppel = seancesSansAppel; self.incoherences = incoherences
    }
}

struct RelanceAppelBody: Encodable, Sendable { let creneauId: String; let jour: String }
public struct RelanceAppelRecue: Decodable, Equatable, Sendable { public let id: String }

public enum VerificationAppels {
    /// « 08:05:00 » → « 8 h 05 ».
    public static func heure(_ t: String) -> String {
        let p = t.split(separator: ":")
        guard p.count >= 2, let h = Int(p[0]) else { return t }
        return "\(h) h \(p[1])"
    }

    public static func titre(_ s: SeanceSansAppel) -> String { "\(s.classe) · \(s.matiere)" }

    public static func detail(_ s: SeanceSansAppel) -> String {
        let etat = s.etat == "non_clos" ? "Appel commencé, pas clos" : "Appel non fait"
        let relances = s.nbRelances == 0 ? "" : (s.nbRelances == 1 ? " · relancé 1 fois" : " · relancé \(s.nbRelances) fois")
        return "\(heure(s.heureDebut)) à \(heure(s.heureFin)) · \(etat) · depuis \(s.minutesDepuisDebut) min\(relances)"
    }

    /// Les séances les plus en retard d'abord (ordre stable à égalité).
    public static func ordonner(_ l: [SeanceSansAppel]) -> [SeanceSansAppel] {
        l.enumerated().sorted { a, b in
            a.element.minutesDepuisDebut != b.element.minutesDepuisDebut ? a.element.minutesDepuisDebut > b.element.minutesDepuisDebut : a.offset < b.offset
        }.map(\.element)
    }

    public static func libelleIncoherence(_ kind: String) -> String {
        switch kind {
        case "absent_puis_present": return "Absent puis présent"
        case "present_malgre_declaration": return "Présent malgré une déclaration d'absence"
        default: return kind
        }
    }

    public static func nomEleve(_ i: IncoherenceAppel) -> String { "\(i.prenom) \(i.nom)" }

    public static func resume(_ v: VerificationAppelsJour) -> String {
        if v.seancesSansAppel.isEmpty && v.incoherences.isEmpty { return "Tous les appels sont faits et cohérents." }
        return "\(v.seancesSansAppel.count) séance(s) sans appel complet, \(v.incoherences.count) incohérence(s)."
    }

    public static func intentionRelance(_ creneau: String, _ jour: String) -> String { "vs-relance:\(creneau):\(jour)" }
}

public extension ApiClient {
    func verificationAppelsJour() async throws -> VerificationAppelsJour { try await get("/vs/verification-appels") }

    /// Relance le professeur d'une séance sans appel.
    func relancerAppel(_ creneauId: String, jour: String, cle: String? = nil) async throws -> RelanceAppelRecue {
        try decoder(try await envoyer("POST", "/vs/appels/relancer", corps: try Self.encodeur.encode(RelanceAppelBody(creneauId: creneauId, jour: jour)), cle: cle))
    }
}

extension Module {
    /// « Appels du jour » (socle 12) : la vie scolaire voit les séances sans appel et les incohérences, et relance le professeur.
    public static let verificationAppels = Module(id: "verificationAppels", titre: "Appels du jour", ordre: 241, symbole: "checklist.checked")
}

extension DeclarationModule {
    public static let verificationAppels = DeclarationModule(.verificationAppels) {
        $0.profil == .personnel && $0.aEtablissement("appel.verifier")
    }
}
