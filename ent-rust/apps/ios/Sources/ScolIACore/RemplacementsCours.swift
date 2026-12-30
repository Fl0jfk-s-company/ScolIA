import Foundation

// Remplacements de cours : demandes adressées à un collègue (socle 15, lot A4 ; ABP-158, 176, 178), miroir de `RemplacementsCours.kt`.
// Le collègue voit la séance à couvrir et un message neutre (jamais la nature de l'absence), accepte, refuse (sans motif) ou accuse
// réception d'une désignation. Le serveur décide de tout. Jamais en cache.

public struct SeanceRemplacement: Decodable, Equatable, Sendable {
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let classe: String
    public let matiereLibelle: String
    public let salle: String?
}

public struct SollicitationCours: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let mode: String
    public let etat: String
    public let accuseLe: String?
    public let seance: SeanceRemplacement?
    public let message: String
}

public extension ApiClient {
    func mesRemplacementsCours() async throws -> [SollicitationCours] { try await get("/personnels/absences/mes-sollicitations") }

    private func geste(_ id: String, _ action: String, _ cle: String?) async throws -> SollicitationCours {
        try decoder(try await envoyer("POST", "/personnels/absences/sollicitations/\(seg(id))/\(action)", corps: Data("{}".utf8), cle: cle))
    }

    func accepterRemplacement(_ id: String, cle: String? = nil) async throws -> SollicitationCours { try await geste(id, "accepter", cle) }
    func refuserRemplacement(_ id: String, cle: String? = nil) async throws -> SollicitationCours { try await geste(id, "refuser", cle) }
    func accuserRemplacement(_ id: String, cle: String? = nil) async throws -> SollicitationCours { try await geste(id, "accuser", cle) }
}

public extension Module {
    static let remplacementsCours = Module(id: "remplacementsCours", titre: "Mes remplacements de cours", ordre: 266, symbole: "calendar.badge.exclamationmark")
}

public enum RemplacementsCours {
    /// Le personnel qui enseigne ; le serveur ne rend que ses propres demandes.
    public static let declaration = DeclarationModule(.remplacementsCours) { c in c.profil == .personnel && c.enseigne }

    public static let familleIntention = "remplacement-cours:"
    public static let aucun = "Aucun remplacement demandé ou prévu."
    public static let accepte = "Remplacement accepté : merci."
    public static let refuse = "Refus enregistré."
    public static let accuse = "Réception confirmée."
    public static let plusOuverte = "Cette demande n'est plus ouverte."

    public static func aRepondre(_ s: SollicitationCours) -> Bool { s.etat == "envoyee" }
    public static func aConfirmer(_ s: SollicitationCours) -> Bool { (s.etat == "designee" || s.etat == "acceptee") && s.accuseLe == nil }

    public static func libelleEtat(_ s: SollicitationCours) -> String {
        if aRepondre(s) { return "En attente de votre réponse" }
        if s.etat == "designee" && s.accuseLe == nil { return "Vous êtes désigné : confirmez la réception" }
        if s.etat == "designee" || s.etat == "acceptee" { return "Prévu" }
        return "Terminé"
    }

    public static func titre(_ s: SollicitationCours) -> String {
        guard let se = s.seance else { return "Séance à couvrir" }
        return "\(DemandesEdt.dateFr(se.jour)) de \(DemandesEdt.heureCourte(se.heureDebut)) à \(DemandesEdt.heureCourte(se.heureFin))"
    }

    public static func detail(_ s: SollicitationCours) -> String {
        guard let se = s.seance else { return s.message }
        var l = [se.matiereLibelle, se.classe]
        if let salle = se.salle, !salle.isEmpty { l.append("salle \(salle)") }
        return l.joined(separator: " · ")
    }

    /// D'abord ce qui attend une réponse, puis ce qui est à confirmer, puis le reste (ordre du serveur conservé).
    public static func trier(_ l: [SollicitationCours]) -> [SollicitationCours] {
        func rang(_ s: SollicitationCours) -> Int { aRepondre(s) ? 0 : (aConfirmer(s) ? 1 : 2) }
        return l.enumerated().sorted { a, b in
            let (x, y) = (rang(a.element), rang(b.element))
            return x == y ? a.offset < b.offset : x < y
        }.map(\.element)
    }

    public static func intention(_ action: String, _ id: String) -> String { "\(familleIntention)\(action):\(id)" }
}
