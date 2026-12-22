import Foundation

// Factures fournisseurs à viser (socle 48, lots CG6a/CG21b ; fiche CG-M1, tranche « visa »), miroir de `FacturesAViser.kt`. Le visa
// mobile donne le « bon à payer » d'une facture rapprochée, ou ouvre un litige avec un motif. Le serveur décide de tout : droits
// (`factures_fournisseurs.valider`, puis `budget.voter` au-delà du seuil de direction), séparation des tâches (le déposant ne vise
// pas sa propre facture, R-CG23), état. Le dépôt, les écarts, les paiements et les écritures restent sur le web (D-003).
// Rien n'est gardé hors ligne.

public struct FactureAViser: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    /// `facture` ou `avoir`.
    public let nature: String
    public let fournisseurNom: String
    public let referenceFournisseur: String
    public let dateFacture: String
    public let dateEcheance: String
    public let totalHtCentimes: Int64
    public let totalTtcCentimes: Int64
    /// `a_rapprocher`, `rapprochee`, `bloquee`, `litige`, `bon_a_payer_1`, `bon_a_payer`, `payee`, `annulee`.
    public let etat: String
    public let niveauBap: String

    public init(id: String, numero: String, nature: String = "facture", fournisseurNom: String = "", referenceFournisseur: String = "",
                dateFacture: String = "", dateEcheance: String = "", totalHtCentimes: Int64 = 0, totalTtcCentimes: Int64 = 0,
                etat: String, niveauBap: String = "comptable") {
        self.id = id
        self.numero = numero
        self.nature = nature
        self.fournisseurNom = fournisseurNom
        self.referenceFournisseur = referenceFournisseur
        self.dateFacture = dateFacture
        self.dateEcheance = dateEcheance
        self.totalHtCentimes = totalHtCentimes
        self.totalTtcCentimes = totalTtcCentimes
        self.etat = etat
        self.niveauBap = niveauBap
    }
}

public struct LigneFactureAViser: Decodable, Equatable, Sendable {
    public let designation: String
    public let quantite: Int
    public let totalHtCentimes: Int64
    public let compteNumero: String
}

public struct RapprochementAViser: Decodable, Equatable, Sendable {
    /// `conforme`, `ecart` ou `sans_commande`.
    public let resultat: String
    public let ecartPrixCentimes: Int64
    public let lignesHorsCommande: Int
    public let lignesNonRecues: Int
    public let dansTolerance: Bool

}

public struct DetailFactureAViser: Decodable, Equatable, Sendable {
    public let facture: FactureAViser
    public let lignes: [LigneFactureAViser]
    public let rapprochement: RapprochementAViser?
}

public extension Module {
    static let facturesAViser = Module(id: "facturesAViser", titre: "Factures à viser", ordre: 156, symbole: "doc.text")
}

public extension ApiClient {
    func facturesAViser(_ etat: String) async throws -> [FactureAViser] { try await get("/comptabilite/achats/factures?etat=\(q(etat))") }

    func detailFactureAViser(_ id: String) async throws -> DetailFactureAViser { try await get("/comptabilite/achats/factures/\(seg(id))") }

    func bonAPayerFacture(_ id: String, cle: String? = nil) async throws -> DetailFactureAViser {
        try await post("/comptabilite/achats/factures/\(seg(id))/bon-a-payer", [:], cle: cle)
    }

    func ouvrirLitigeFacture(_ id: String, motif: String, cle: String? = nil) async throws -> DetailFactureAViser {
        try await post("/comptabilite/achats/factures/\(seg(id))/litige", ["motif": motif], cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum FacturesAViser {
    public static let prefixeChemins = "/comptabilite/achats/factures"

    public static let declaration = DeclarationModule(.facturesAViser) { c in
        c.profil == .personnel && (c.a("factures_fournisseurs.valider") || c.a("budget.voter"))
    }

    /// États présentés au visa : rapprochée (premier visa) et premier visa donné (visa de la direction).
    public static let etatsAViser = ["rapprochee", "bon_a_payer_1"]

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "a_rapprocher": return "À rapprocher"
        case "rapprochee": return "Rapprochée"
        case "bloquee": return "Bloquée"
        case "litige": return "En litige"
        case "bon_a_payer_1": return "Premier visa donné"
        case "bon_a_payer": return "Bon à payer"
        case "payee": return "Payée"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func libelleRapprochement(_ r: RapprochementAViser) -> String {
        switch r.resultat {
        case "conforme": return "Conforme à la commande et aux réceptions"
        case "ecart":
            var t = "Écart de \(Bourses.euros(r.ecartPrixCentimes)) avec la commande" + (r.dansTolerance ? " (dans la tolérance)" : " (hors tolérance)")
            if r.lignesNonRecues > 0 { t += ", \(r.lignesNonRecues) ligne(s) non reçue(s)" }
            if r.lignesHorsCommande > 0 { t += ", \(r.lignesHorsCommande) ligne(s) hors commande" }
            return t
        case "sans_commande": return "Sans commande rattachée"
        default: return r.resultat
        }
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    /// Montant signé : un avoir s'affiche en négatif.
    public static func montant(_ f: FactureAViser) -> String { Bourses.euros(f.nature == "avoir" ? -f.totalTtcCentimes : f.totalTtcCentimes) }

    public static func visable(_ f: FactureAViser) -> Bool { etatsAViser.contains(f.etat) }

    /// Libellé du bouton : le second visa est celui de la direction.
    public static func libelleVisa(_ f: FactureAViser) -> String { f.etat == "bon_a_payer_1" ? "Visa de la direction : bon à payer" : "Bon à payer" }

    /// Un litige exige un motif d'au moins 5 caractères utiles ; `nil` rend le bouton inactif.
    public static func litige(_ motif: String) -> String? {
        let m = String(motif.trimmingCharacters(in: .whitespacesAndNewlines).prefix(500))
        return m.count >= 5 ? m : nil
    }

    public static func intention(_ verbe: String, _ id: String) -> String { "factures-\(verbe):\(id)" }
}
