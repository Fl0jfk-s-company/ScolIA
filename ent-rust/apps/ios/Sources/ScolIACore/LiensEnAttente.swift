import Foundation

// Mes liens à confirmer (socle 2, lot A0 ; famille), miroir de `LiensEnAttente.kt`.
// Routes `GET /dossier/mes-liens-en-attente` et `POST /dossier/mes-liens-en-attente/{id}/reponse`. La personne que l'établissement a
// déclarée responsable d'un élève confirme ou refuse : aucun accès n'est ouvert avant sa réponse. Le serveur est seul juge (le lien
// doit être le sien). Jamais en cache hors ligne.

public struct LienEnAttente: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let elevePrenom: String
    public let eleveInitiale: String
    public let lien: String
    public let demandeLe: String

    enum CodingKeys: String, CodingKey { case id, elevePrenom, eleveInitiale, lien, demandeLe }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        elevePrenom = try c.decodeIfPresent(String.self, forKey: .elevePrenom) ?? ""
        eleveInitiale = try c.decodeIfPresent(String.self, forKey: .eleveInitiale) ?? ""
        lien = try c.decodeIfPresent(String.self, forKey: .lien) ?? ""
        demandeLe = try c.decodeIfPresent(String.self, forKey: .demandeLe) ?? ""
    }

    public init(id: String, elevePrenom: String = "", eleveInitiale: String = "", lien: String = "", demandeLe: String = "") {
        self.id = id; self.elevePrenom = elevePrenom; self.eleveInitiale = eleveInitiale; self.lien = lien; self.demandeLe = demandeLe
    }
}

struct ReponseLienCorps: Encodable { let accepter: Bool }

public extension ApiClient {
    func mesLiensEnAttente() async throws -> [LienEnAttente] { try await get("/dossier/mes-liens-en-attente") }

    func repondreLienEnAttente(_ id: String, accepter: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/dossier/mes-liens-en-attente/\(seg(id))/reponse", corps: try Self.encodeur.encode(ReponseLienCorps(accepter: accepter)), cle: cle)
    }
}

public extension Module {
    static let liensEnAttente = Module(id: "liensEnAttente", titre: "Mes liens à confirmer", ordre: 153, symbole: "person.badge.shield.checkmark")
}

public enum LiensEnAttente {
    /// Famille seulement ; le serveur ne rend que les liens de la personne connectée.
    public static let declaration = DeclarationModule(.liensEnAttente) { $0.profil == .famille }

    public static let familleIntention = "lien-en-attente:"
    public static let aucun = "Aucune confirmation en attente."
    public static let intro = "L'établissement vous a déclaré(e) responsable d'un élève. Vérifiez et répondez : aucun accès n'est ouvert avant votre réponse."
    public static let refus = "Ce lien ne peut pas être traité ici. Adressez-vous au secrétariat de l'établissement."

    /// « Vous êtes déclaré(e) responsable de Léa M. (mère) » ; dégradé sans prénom ni lien.
    public static func libelle(_ l: LienEnAttente) -> String {
        let prenom = l.elevePrenom.trimmingCharacters(in: .whitespacesAndNewlines)
        var initiale = l.eleveInitiale.trimmingCharacters(in: .whitespacesAndNewlines)
        while initiale.hasSuffix(".") { initiale.removeLast() }
        initiale = initiale.trimmingCharacters(in: .whitespacesAndNewlines)
        var eleve = prenom
        if !initiale.isEmpty {
            if !eleve.isEmpty { eleve += " " }
            eleve += initiale.uppercased() + "."
        }
        if eleve.isEmpty { eleve = "un élève" }
        let nature = l.lien.trimmingCharacters(in: .whitespacesAndNewlines)
        return nature.isEmpty ? "Vous êtes déclaré(e) responsable de \(eleve)" : "Vous êtes déclaré(e) responsable de \(eleve) (\(nature))"
    }

    /// Libellé accessible d'un bouton, qui rappelle l'élève concerné.
    public static func libelleBouton(_ action: String, _ l: LienEnAttente) -> String { "\(action) : \(libelle(l))" }

    /// Les demandes les plus anciennes d'abord, puis le prénom.
    public static func trier(_ l: [LienEnAttente]) -> [LienEnAttente] {
        l.sorted { a, b in
            if a.demandeLe != b.demandeLe { return a.demandeLe < b.demandeLe }
            if a.elevePrenom != b.elevePrenom { return a.elevePrenom < b.elevePrenom }
            return a.id < b.id
        }
    }

    public static func messageIssue(_ accepter: Bool) -> String {
        accepter ? "Lien confirmé : vous avez maintenant accès aux informations de cet élève."
                 : "Demande refusée : aucun accès n'a été ouvert. L'établissement en est informé."
    }

    public static func intention(_ id: String, accepter: Bool) -> String { "lien-en-attente:\(id):\(accepter)" }
}
