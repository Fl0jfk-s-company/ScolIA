import Foundation

// « Mes bulletins » (socle 49, lot RH16) : la liste de mes bulletins validés et le détail de l'un d'eux, en lecture seule.
// Miroir de `PaieBulletins.kt`. Le serveur décide de tout (`ent-api/src/paie_rh16.rs`) : le salarié est retrouvé par sa
// session, seuls les bulletins d'un calcul validé sortent, chaque ouverture du détail est journalisée côté serveur, rien
// d'interne ne sort. Jamais mis en cache hors ligne : données de paie. PDF et dépôt au coffre : lot suivant.

// MARK: - Modèles (décodés avec `.convertFromSnakeCase`)

public struct MonBulletinResume: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let annee: Int
    public let mois: Int
    public let brutCentimes: Int64
    public let netAPayerCentimes: Int64
    public init(id: String, numero: String, annee: Int, mois: Int, brutCentimes: Int64, netAPayerCentimes: Int64) {
        self.id = id; self.numero = numero; self.annee = annee; self.mois = mois
        self.brutCentimes = brutCentimes; self.netAPayerCentimes = netAPayerCentimes
    }
}

public struct MaLigneBulletin: Decodable, Equatable, Sendable {
    public let rubrique: String
    public let nature: String
    public let baseCentimes: Int64
    public let tauxSalPm: Int64?
    public let montantSalCentimes: Int64
    public init(rubrique: String, nature: String, baseCentimes: Int64, tauxSalPm: Int64?, montantSalCentimes: Int64) {
        self.rubrique = rubrique; self.nature = nature; self.baseCentimes = baseCentimes
        self.tauxSalPm = tauxSalPm; self.montantSalCentimes = montantSalCentimes
    }
}

public struct MonBulletin: Decodable, Equatable, Sendable {
    public let resume: MonBulletinResume
    public let totalCotisationsSalCentimes: Int64
    public let netSocialCentimes: Int64
    public let netImposableCentimes: Int64
    public let pasCentimes: Int64
    public let pasTauxPm: Int64
    public let netAvantPasCentimes: Int64
    public let lignes: [MaLigneBulletin]
}

// MARK: - Appels

public enum CheminsPaieBulletins {
    public static let liste = "/rh/moi/bulletins"
    public static func detail(_ id: String) -> String { "/rh/moi/bulletins/\(seg(id))" }
    public static func pdf(_ id: String) -> String { "/rh/moi/bulletins/\(seg(id))/pdf" }
}

public extension ApiClient {
    /// Mes bulletins, le plus récent d'abord. Jamais mis en cache hors ligne.
    func paieMesBulletins() async throws -> [MonBulletinResume] { try await get(CheminsPaieBulletins.liste) }

    /// Le détail d'un de mes bulletins (l'ouverture est journalisée par le serveur).
    func paieMonBulletin(_ id: String) async throws -> MonBulletin { try await get(CheminsPaieBulletins.detail(id)) }

    /// Mon bulletin en PDF (RH16b) : octets bruts, jamais mis en cache ; chaque ouverture est journalisée par le serveur.
    func paieMonBulletinPdf(_ id: String) async throws -> Data { try await getBrut(CheminsPaieBulletins.pdf(id)) }
}

// MARK: - Logique d'écran (mêmes textes que le web et Android)

public enum PaieBulletins {
    public static let aucunBulletin = "Aucun bulletin pour le moment. Ils apparaissent ici une fois la paie du mois validée."
    public static let confidentiel = "Ce bulletin n'est visible que par vous. Chaque ouverture est enregistrée."

    private static let mois = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                               "septembre", "octobre", "novembre", "décembre"]

    /// « décembre 2026 » ; un mois hors 1 à 12 est rendu en chiffres.
    public static func periode(annee: Int, mois m: Int) -> String {
        (1...12).contains(m) ? "\(mois[m - 1]) \(annee)" : "\(m)/\(annee)"
    }

    /// `152000` → « 1 520,00 € » (espaces simples, virgule décimale, signe moins devant), sans dépendre de la locale.
    public static func euros(_ centimes: Int64) -> String {
        let signe = centimes < 0 ? "-" : ""
        let abs = centimes < 0 ? -centimes : centimes
        let chiffres = String(abs / 100)
        var groupes: [String] = []
        var reste = Substring(chiffres)
        while reste.count > 3 {
            groupes.insert(String(reste.suffix(3)), at: 0)
            reste = reste.dropLast(3)
        }
        groupes.insert(String(reste), at: 0)
        let dec = String(abs % 100)
        return "\(signe)\(groupes.joined(separator: " ")),\(dec.count < 2 ? "0" + dec : dec) €"
    }

    /// Taux en millionièmes → « 6,9 % » (deux décimales au plus, zéros inutiles ôtés).
    public static func taux(_ pm: Int64) -> String {
        let centiemes = pm / 100
        let entier = centiemes / 100
        var dec = String(centiemes % 100)
        if dec.count < 2 { dec = "0" + dec }
        while dec.hasSuffix("0") { dec.removeLast() }
        return (dec.isEmpty ? "\(entier)" : "\(entier),\(dec)") + " %"
    }

    public static func libelleRubrique(_ code: String) -> String {
        switch code {
        case "salaire_base": return "Salaire de base"
        case "vieillesse_plafonnee": return "Retraite de base (plafonnée)"
        case "vieillesse_deplafonnee": return "Retraite de base (déplafonnée)"
        case "maladie": return "Maladie"
        case "csg_deductible": return "CSG déductible"
        case "csg_non_deductible": return "CSG non déductible"
        case "crds": return "CRDS"
        default:
            let t = code.replacingOccurrences(of: "_", with: " ")
            return t.prefix(1).uppercased() + t.dropFirst()
        }
    }

    public static func libelleNature(_ code: String) -> String {
        switch code {
        case "gain": return "Gains"
        case "cotisation": return "Cotisations salariales"
        case "reduction": return "Réductions"
        case "non_soumis": return "Éléments non soumis"
        case "retenue": return "Retenues"
        default: return "Autres"
        }
    }

    /// Lignes regroupées par nature, dans l'ordre d'apparition (le serveur trie déjà).
    public static func groupes(_ b: MonBulletin) -> [(titre: String, lignes: [MaLigneBulletin])] {
        var ordre: [String] = []
        var parNature: [String: [MaLigneBulletin]] = [:]
        for l in b.lignes {
            if parNature[l.nature] == nil { ordre.append(l.nature) }
            parNature[l.nature, default: []].append(l)
        }
        return ordre.map { (libelleNature($0), parNature[$0] ?? []) }
    }

    public static func titreListe(_ r: MonBulletinResume) -> String { periode(annee: r.annee, mois: r.mois) }

    public static func detailListe(_ r: MonBulletinResume) -> String {
        "Brut \(euros(r.brutCentimes)) · Net à payer \(euros(r.netAPayerCentimes))"
    }
}
