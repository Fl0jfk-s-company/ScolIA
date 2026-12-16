import Foundation

// « Mes variables de paie » (socle 49, lots RH4a à RH4c, écran RH-M1) : les éléments variables du mois qui me concernent
// (heures, absences, retenues, primes) et la contestation d'une variable, tant que la période est ouverte. Miroir de
// `PaieVariables.kt`. Le serveur décide de tout (`ent-api/src/paie_rh_temps.rs`) : le salarié est retrouvé par sa session,
// il ne voit que ses propres variables, une variable d'un autre est « introuvable ». Aucune rémunération, aucun NIR ni IBAN.
// Jamais mis en cache hors ligne (données de paie). Fichier à part (extensions).

// MARK: - Modèles (décodés avec `.convertFromSnakeCase`)

public struct MaPeriodePaie: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let mois: String
    public let etat: String
    public init(id: String, mois: String, etat: String) { self.id = id; self.mois = mois; self.etat = etat }
}

public struct MaVariablePaie: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let rubriqueLibelle: String
    public let unite: String
    public let quantite: Int64
    public let regularisation: Bool
    public let sourceType: String
    public let etat: String
    public init(id: String, rubriqueLibelle: String, unite: String, quantite: Int64, regularisation: Bool = false,
                sourceType: String, etat: String) {
        self.id = id; self.rubriqueLibelle = rubriqueLibelle; self.unite = unite; self.quantite = quantite
        self.regularisation = regularisation; self.sourceType = sourceType; self.etat = etat
    }
}

public struct MaContestationPaie: Decodable, Equatable, Sendable {
    public let id: String
    public let etat: String
    public let reponse: String?
}

// MARK: - Appels

public enum CheminsPaieVariables {
    public static let periodes = "/paie/mes-periodes"
    public static func variables(_ periode: String) -> String { "/paie/periodes/\(seg(periode))/mes-variables" }
    public static func contestation(_ variable: String) -> String { "/paie/variables/\(seg(variable))/contestation" }
}

public extension ApiClient {
    /// Les périodes où j'ai des variables, la plus récente d'abord.
    func paieMesPeriodes() async throws -> [MaPeriodePaie] { try await get(CheminsPaieVariables.periodes) }

    /// Mes variables d'une période.
    func paieMesVariables(_ periode: String) async throws -> [MaVariablePaie] {
        try await get(CheminsPaieVariables.variables(periode))
    }

    /// Je conteste une variable qui me concerne. `cle` : même intention rejouée = même clé d'idempotence.
    func paieContester(_ variable: String, motif: String, cle: String? = nil) async throws -> MaContestationPaie {
        try await post(CheminsPaieVariables.contestation(variable),
                       ["motif": motif.trimmingCharacters(in: .whitespacesAndNewlines)], cle: cle)
    }
}

// MARK: - Logique d'écran (mêmes textes que le web et Android)

public enum PaieVariables {
    public static let aucuneVariable = "Aucun élément variable n'est enregistré à votre nom pour le moment."
    public static let moisArrete = "Ce mois est arrêté : les variables ne peuvent plus être contestées."
    public static let contestationEnvoyee = "Votre contestation est enregistrée : la gestion va vous répondre."
    public static let aideContestation = "Expliquez ce qui ne va pas (3 à 300 caractères). Rien n'est modifié tant que la gestion n'a pas répondu."

    private static let mois = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                               "septembre", "octobre", "novembre", "décembre"]

    /// « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle.
    public static func moisEnLettres(_ iso: String) -> String {
        let p = iso.split(separator: "-")
        guard p.count == 3, let a = Int(p[0]), let m = Int(p[1]), (1...12).contains(m) else { return iso }
        return "\(mois[m - 1]) \(a)"
    }

    public static func libelleEtatPeriode(_ code: String) -> String {
        switch code {
        case "ouverte": return "Ouverte"
        case "arretee": return "Arrêtée"
        default: return "État inconnu"
        }
    }

    public static func libelleEtatVariable(_ code: String) -> String {
        switch code {
        case "brouillon": return "À valider"
        case "validee": return "Validée"
        case "annulee": return "Annulée"
        default: return "État inconnu"
        }
    }

    public static func libelleSource(_ code: String) -> String {
        switch code {
        case "absp_element": return "Absence ou élément de paie"
        case "rh_heure": return "Heure déclarée"
        case "decision": return "Décision de la direction"
        case "manuelle": return "Saisie à la main"
        default: return "Source inconnue"
        }
    }

    /// « 12,50 € », « -30,00 € ».
    public static func euros(_ centimes: Int64) -> String {
        let a = centimes.magnitude
        let c = a % 100
        return "\(centimes < 0 ? "-" : "")\(a / 100),\(c < 10 ? "0" : "")\(c) €"
    }

    /// Quantité selon l'unité : `heure` et `jour` en millièmes, `centimes` en euros.
    public static func phraseQuantite(unite: String, _ q: Int64) -> String {
        let signe = q < 0 ? "-" : ""
        let a = q.magnitude
        switch unite {
        case "heure":
            let c = (a % 1000) / 10
            return "\(signe)\(a / 1000),\(c < 10 ? "0" : "")\(c) h"
        case "jour":
            let m = a % 1000
            return "\(signe)\(a / 1000),\(m < 10 ? "00" : m < 100 ? "0" : "")\(m) j"
        case "centimes": return euros(q)
        default: return String(q)
        }
    }

    /// Contestable tant que la période est ouverte et que la variable n'est pas annulée.
    public static func contestable(_ p: MaPeriodePaie, _ v: MaVariablePaie) -> Bool { p.etat == "ouverte" && v.etat != "annulee" }

    /// Motif libre : 3 à 300 caractères (le serveur revérifie).
    public static func motifValide(_ m: String) -> Bool { (3...300).contains(m.trimmingCharacters(in: .whitespacesAndNewlines).count) }

    public static func titre(_ v: MaVariablePaie) -> String {
        v.regularisation ? "\(v.rubriqueLibelle) (régularisation d'un mois précédent)" : v.rubriqueLibelle
    }
}
