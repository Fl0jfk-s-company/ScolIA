import Foundation

// Bourses et aides de la famille (socle 26, lecture seule), miroir de `Bourses.kt`. Sources : `ent-db/src/bourses_b1.rs`
// (`GET /moi/bourses`) et `ent-db/src/bourses_b6.rs` (`GET /moi/aides`). Le serveur décide qui voit quoi (responsable de
// l'élève ou élève majeur, jamais un autre foyer) et ne renvoie que le libellé du motif codé. Montants en centimes entiers.
// La saisie, la décision et les recours restent sur le web (D-003). Rien en cache hors ligne.

public struct DossierBourseFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveNom: String
    public let elevePrenom: String
    public let anneeScolaire: String
    public let campagneLibelle: String
    public let statut: String
    public let statutLibelle: String
    public let echelon: Int?
    public let montantAnnuelCentimes: Int64?
    /// Les trois versements trimestriels d'un dossier accordé.
    public let trimestresCentimes: [Int64]?
    public let modeVersement: String?
    public let motifLibelle: String?
    public init(id: String, eleveNom: String = "", elevePrenom: String = "", anneeScolaire: String = "", campagneLibelle: String = "", statut: String = "", statutLibelle: String = "", echelon: Int? = nil, montantAnnuelCentimes: Int64? = nil, trimestresCentimes: [Int64]? = nil, modeVersement: String? = nil, motifLibelle: String? = nil) {
        self.id = id; self.eleveNom = eleveNom; self.elevePrenom = elevePrenom; self.anneeScolaire = anneeScolaire
        self.campagneLibelle = campagneLibelle; self.statut = statut; self.statutLibelle = statutLibelle; self.echelon = echelon
        self.montantAnnuelCentimes = montantAnnuelCentimes; self.trimestresCentimes = trimestresCentimes
        self.modeVersement = modeVersement; self.motifLibelle = motifLibelle
    }
}

public struct PrimeFamille: Decodable, Equatable, Sendable {
    public let elevePrenom: String
    public let natureLibelle: String
    public let montantCentimes: Int64
    public let anneeScolaire: String
    public init(elevePrenom: String, natureLibelle: String, montantCentimes: Int64, anneeScolaire: String) {
        self.elevePrenom = elevePrenom; self.natureLibelle = natureLibelle; self.montantCentimes = montantCentimes; self.anneeScolaire = anneeScolaire
    }
}

public struct AideLocaleFamille: Decodable, Equatable, Sendable {
    public let elevePrenom: String
    public let dispositifLibelle: String
    public let financeurLibelle: String
    public let cibleLibelle: String
    public let montantCentimes: Int64
    public let anneeScolaire: String
}

/// `GET /moi/aides` : primes et aides locales dont le règlement est publié.
public struct AidesFamille: Decodable, Equatable, Sendable {
    public let primes: [PrimeFamille]
    public let aidesLocales: [AideLocaleFamille]
    public init(primes: [PrimeFamille] = [], aidesLocales: [AideLocaleFamille] = []) { self.primes = primes; self.aidesLocales = aidesLocales }
}

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour toute règle.
public extension Module {
    /// Bourses et aides (socle 26) : décisions, primes, aides locales et fonds des enfants, en lecture seule. Famille et élève majeur.
    static let bourses = Module(id: "bourses", titre: "Bourses", ordre: 106, symbole: "eurosign.circle")
}

public extension DeclarationModule {
    static let bourses = DeclarationModule(.bourses) { $0.profil == .famille || ($0.profil == .eleve && $0.eleveMajeur) }
}

public enum Bourses {
    public static let nomsTrimestres = ["1er trimestre", "2e trimestre", "3e trimestre"]

    /// `45000` → « 450,00 € » : arithmétique entière, jamais de flottant.
    public static func euros(_ centimes: Int64) -> String {
        let signe = centimes < 0 ? "-" : ""
        let a = centimes.magnitude
        let reste = a % 100
        return "\(signe)\(a / 100),\(reste < 10 ? "0" : "")\(reste) €"
    }

    public static func libelleMode(_ mode: String?) -> String {
        switch mode {
        case "deduction": return "Déduite de la facture de l'établissement"
        case "famille": return "Versée à la famille"
        default: return ""
        }
    }

    /// Lignes lisibles d'un dossier, dans l'ordre d'affichage.
    public static func lignes(_ d: DossierBourseFamille) -> [String] {
        var l: [String] = []
        if let e = d.echelon { l.append("Échelon : \(e)") }
        if let m = d.montantAnnuelCentimes { l.append("Montant annuel : \(euros(m))") }
        let mode = libelleMode(d.modeVersement)
        if !mode.isEmpty { l.append(mode) }
        if let t = d.trimestresCentimes {
            for (c, n) in zip(t, nomsTrimestres) { l.append("\(n) : \(euros(c))") }
        }
        if let m = d.motifLibelle { l.append("Motif : \(m)") }
        return l
    }

    public static func libellePrime(_ p: PrimeFamille) -> String {
        "\(p.elevePrenom) — \(p.natureLibelle) \(p.anneeScolaire) : \(euros(p.montantCentimes))"
    }

    public static func libelleAide(_ a: AideLocaleFamille) -> String {
        "\(a.elevePrenom) — \(a.dispositifLibelle) (\(a.financeurLibelle), \(a.cibleLibelle)) \(a.anneeScolaire) : \(euros(a.montantCentimes))"
    }

    public static func vide(_ dossiers: [DossierBourseFamille], _ aides: AidesFamille) -> Bool {
        dossiers.isEmpty && aides.primes.isEmpty && aides.aidesLocales.isEmpty
    }
}

public extension ApiClient {
    func mesBourses() async throws -> [DossierBourseFamille] { try await get("/moi/bourses") }
    func mesAides() async throws -> AidesFamille { try await get("/moi/aides") }
}
