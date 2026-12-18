import Foundation

// Achats : réception des commandes (socle 48, lot CG4 ; fiche CG-M1, tranche « réceptions »), miroir d'`Achats.kt`. Les
// demandes d'achat ont leur propre module. Le serveur décide de tout (droit `achats.receptionner`, écarts, alertes) ;
// les écarts, commandes, factures et paiements restent sur le web (D-003). Rien n'est gardé hors ligne.

public struct CommandeAchat: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let fournisseurNom: String
    public let objet: String
    /// `emise`, `partielle`, `recue`, `close`, `annulee`.
    public let etat: String
    public let dateLivraisonPrevue: String?
    public let lieuLivraison: String?
    public let totalTtcCentimes: Int64
}

public struct LigneCommandeAchat: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let designation: String
    public let quantite: Int
    public let unite: String
    public let resteARecevoir: Int

    public init(id: String, designation: String, quantite: Int = 0, unite: String = "", resteARecevoir: Int = 0) {
        self.id = id
        self.designation = designation
        self.quantite = quantite
        self.unite = unite
        self.resteARecevoir = resteARecevoir
    }
}

public struct DetailCommandeAchat: Decodable, Equatable, Sendable {
    public let commande: CommandeAchat
    public let lignes: [LigneCommandeAchat]
}

public struct ReceptionLigneAchatBody: Encodable, Equatable, Sendable {
    public let commandeLigneId: String
    public let quantiteConforme: Int
}

public struct ReceptionAchatBody: Encodable, Equatable, Sendable {
    public let dateReception: String
    public let lignes: [ReceptionLigneAchatBody]
}

public struct ResultatReceptionAchat: Decodable, Equatable, Sendable {
    public let commandeEtat: String
    public let alertes: [String]
}

public extension Module {
    static let achats = Module(id: "receptionsAchats", titre: "Réceptions", ordre: 182, symbole: "shippingbox")
}

public extension ApiClient {
    func commandesAchats(_ etat: String) async throws -> [CommandeAchat] { try await get("/comptabilite/achats/commandes?etat=\(q(etat))") }

    func detailCommandeAchat(_ id: String) async throws -> DetailCommandeAchat { try await get("/comptabilite/achats/commandes/\(seg(id))") }

    func recevoirCommandeAchat(_ id: String, _ corps: ReceptionAchatBody, cle: String? = nil) async throws -> ResultatReceptionAchat {
        try decoder(try await envoyer("POST", "/comptabilite/achats/commandes/\(seg(id))/receptions", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum Achats {
    public static let prefixeChemins = "/comptabilite/achats/"

    public static let declaration = DeclarationModule(.achats) { c in
        c.profil == .personnel && c.a("achats.receptionner")
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "emise": return "Émise"
        case "partielle": return "Reçue en partie"
        case "recue": return "Reçue"
        case "close": return "Close"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func receptionnable(_ c: CommandeAchat) -> Bool { c.etat == "emise" || c.etat == "partielle" }

    /// « Tout reçu conforme » : une ligne par ligne à recevoir, avec le reste ; rien si tout est reçu.
    public static func receptionComplete(_ d: DetailCommandeAchat, jour: String) -> ReceptionAchatBody? {
        let lignes = d.lignes.filter { $0.resteARecevoir > 0 }.map { ReceptionLigneAchatBody(commandeLigneId: $0.id, quantiteConforme: $0.resteARecevoir) }
        return lignes.isEmpty ? nil : ReceptionAchatBody(dateReception: jour, lignes: lignes)
    }

    public static func intention(_ verbe: String, _ id: String) -> String { "achats-\(verbe):\(id)" }
}
