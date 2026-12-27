import Foundation

// Prévention des violences et du harcèlement (migration 7010), miroir de `Prevention.kt`. Familles : annonce de la
// passation et opposition ; personnes désignées : leurs séances, les élèves à ne pas solliciter, les nombres de copies.
// Aucune réponse d'élève n'est saisie ni affichée (le questionnaire est sur papier). La conduite reste sur le web (D-003).

public struct CampagneFamille: Decodable, Equatable, Sendable {
    public let campagneId: String
    public let nature: String
    public let eleveId: String
    public let prenom: String
    public let passationDebut: String
    public let passationFin: String
    public let opposee: Bool
    public let peutEcrire: Bool
    public let texte: String
    /// Une carte par enfant et par campagne.
    public var cle: String { "\(campagneId):\(eleveId)" }
}

public struct CampagnePrevention: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nature: String
    public let annee: Int
    public let passationDebut: String
    public let passationFin: String
    public let close: Bool
}

public struct SeancePrevention: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let classe: String
    public let prevueLe: String
    public let enseignant: String?
    public let formee: String?
    public let etat: String
    public let recueillis: Int?
    public let nominatifs: Int?
    public let preoccupants: Int?
    public let opposes: [String]
}

public struct CampagnePreventionDetail: Decodable, Equatable, Sendable {
    public let campagne: CampagnePrevention
    public let seances: [SeancePrevention]
}

public struct OppositionPreventionBody: Encodable, Equatable, Sendable {
    public let eleveId: String
}

public struct EtatSeancePreventionBody: Encodable, Equatable, Sendable {
    public let etat: String
    public let recueillis: Int?
    public let nominatifs: Int?
    public let preoccupants: Int?
    public init(etat: String, recueillis: Int? = nil, nominatifs: Int? = nil, preoccupants: Int? = nil) {
        self.etat = etat; self.recueillis = recueillis; self.nominatifs = nominatifs; self.preoccupants = preoccupants
    }
}

public extension Module {
    static let maPrevention = Module(id: "ma_prevention", titre: "Prévention", ordre: 113, symbole: "shield")
    static let passationsPrevention = Module(id: "passations_prevention", titre: "Passations de prévention", ordre: 114, symbole: "shield.lefthalf.filled")
}

public let declarationMaPrevention = DeclarationModule(.maPrevention) { $0.profil == .famille }
/// Personnel susceptible d'être désigné (enseignants, vie scolaire, infirmerie, direction). Une désignation n'est pas un
/// droit : le serveur liste ce qui concerne la personne.
public let declarationPassationsPrevention = DeclarationModule(.passationsPrevention) { c in
    c.profil == .personnel && ["cahier.ecrire", "appel.verifier", "sante.registre.saisir", "prevention.gerer"].contains { c.a($0) }
}

/// Logique d'écran pure, miroir de `object Prevention` (Kotlin). Le serveur reste la référence pour toute règle.
public enum Prevention {
    public static func libelleNature(_ n: String) -> String {
        switch n {
        case "vss": return "Questionnaire sur les violences"
        case "harcelement": return "Grille sur le harcèlement"
        default: return "Campagne de prévention"
        }
    }

    public static func periode(_ debut: String, _ fin: String) -> String { "Du \(Recus.date(debut)) au \(Recus.date(fin))" }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "prevue": return "Prévue"
        case "faite": return "Faite"
        case "reportee": return "Reportée"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func aNoter(_ c: CampagnePrevention, _ s: SeancePrevention) -> Bool {
        !c.close && (s.etat == "prevue" || s.etat == "reportee")
    }

    /// Corps d'une séance faite, ou `nil` si les nombres saisis ne tiennent pas (le serveur revérifie).
    public static func faite(_ recueillis: String, _ nominatifs: String, _ preoccupants: String) -> EtatSeancePreventionBody? {
        func lu(_ s: String) -> Int? { Int(s.trimmingCharacters(in: .whitespaces)) }
        guard let r = lu(recueillis), let n = lu(nominatifs), let p = lu(preoccupants),
              (0...100).contains(r), n >= 0, n <= r, p >= 0, p <= r else { return nil }
        return EtatSeancePreventionBody(etat: "faite", recueillis: r, nominatifs: n, preoccupants: p)
    }

    public static func comptes(_ s: SeancePrevention) -> String? {
        s.recueillis.map { "Recueillis : \($0). Nominatifs : \(s.nominatifs ?? 0). Préoccupants : \(s.preoccupants ?? 0)." }
    }
}

public extension ApiClient {
    func preventionFamille() async throws -> [CampagneFamille] { try await get("/prevention/famille") }

    func preventionOpposer(campagne: String, eleve: String, opposer: Bool, cle: String? = nil) async throws {
        let geste = opposer ? "opposition" : "retrait"
        _ = try await envoyer("POST", "/prevention/famille/campagnes/\(seg(campagne))/\(geste)",
                              corps: try Self.encodeur.encode(OppositionPreventionBody(eleveId: eleve)), cle: cle)
    }

    func preventionCampagnes() async throws -> [CampagnePrevention] { try await get("/prevention/campagnes") }

    func preventionCampagne(_ id: String) async throws -> CampagnePreventionDetail {
        try await get("/prevention/campagnes/\(seg(id))")
    }

    func preventionNoterSeance(_ seance: String, _ corps: EtatSeancePreventionBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/prevention/seances/\(seg(seance))/etat", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}
