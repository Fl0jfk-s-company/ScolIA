import Foundation

// Instances et vie démocratique (socle 46, lots DEM0 et DEM1), lecture seule. Miroir de `Instances.kt` : le personnel qui lit les
// instances voit celles de l'année, l'état de leur composition (jamais de coordonnées) et ses propres mandats. Créations, mandats,
// scrutins des délégués et saisies restent sur le web (D-003). Décodé avec `.convertFromSnakeCase`.

public struct AnneeCouranteMobile: Decodable, Equatable, Sendable {
    public let anneeId: String
    public let libelle: String
    public init(anneeId: String, libelle: String) { self.anneeId = anneeId; self.libelle = libelle }
}

public struct InstanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeCode: String?
    public let libelle: String
    public let du: String
    public let au: String?
    public let etat: String
    public init(id: String, typeCode: String? = nil, libelle: String, du: String, au: String? = nil, etat: String) {
        self.id = id; self.typeCode = typeCode; self.libelle = libelle; self.du = du; self.au = au; self.etat = etat
    }
}

/// Seuls les indicateurs utiles à la lecture sont décodés ; les sièges restent sur le web.
public struct CompositionMobile: Decodable, Equatable, Sendable {
    public let instance: InstanceMobile
    public let date: String
    public let enExerciceDeliberatif: Int
    public let vacants: Int
    public let complete: Bool
    public init(instance: InstanceMobile, date: String, enExerciceDeliberatif: Int, vacants: Int, complete: Bool) {
        self.instance = instance; self.date = date; self.enExerciceDeliberatif = enExerciceDeliberatif
        self.vacants = vacants; self.complete = complete
    }
}

public struct MandatMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let instanceId: String
    public let instanceLibelle: String
    public let collegeCode: String?
    /// `titulaire` ou `suppleant`.
    public let qualite: String
    public let fondement: String
    public let du: String
    public let auPrevu: String?
    public let closLe: String?
    public init(id: String, instanceId: String, instanceLibelle: String, collegeCode: String? = nil, qualite: String,
                fondement: String, du: String, auPrevu: String? = nil, closLe: String? = nil) {
        self.id = id; self.instanceId = instanceId; self.instanceLibelle = instanceLibelle; self.collegeCode = collegeCode
        self.qualite = qualite; self.fondement = fondement; self.du = du; self.auPrevu = auPrevu; self.closLe = closLe
    }
}

public extension Module {
    static let instances = Module(id: "instances", titre: "Instances", ordre: 147, symbole: "list.bullet")
}

public enum CheminsInstances {
    public static let anneeCourante = "/instances/annee-courante"
    public static let mesMandats = "/mandats/mes"
    public static func instances(annee: String) -> String { "/instances?annee=\(q(annee))" }
    public static func composition(_ id: String, date: String) -> String { "/instances/\(seg(id))/composition?date=\(q(date))" }
}

public extension ApiClient {
    func anneeCouranteInstances() async throws -> AnneeCouranteMobile? { try await get(CheminsInstances.anneeCourante) }
    func instancesDeLAnnee(_ annee: String) async throws -> [InstanceMobile] { try await get(CheminsInstances.instances(annee: annee)) }
    func compositionInstance(_ id: String, date: String) async throws -> CompositionMobile {
        try await get(CheminsInstances.composition(id, date: date))
    }
    func mesMandatsInstances() async throws -> [MandatMobile] { try await get(CheminsInstances.mesMandats) }
}

public enum Instances {
    /// Visible du personnel qui lit les instances ; le serveur reste seul juge.
    public static let declaration = DeclarationModule(.instances) { c in
        c.profil == .personnel && c.aEtablissement("instances.lire")
    }

    public static func libelleQualite(_ q: String) -> String {
        switch q {
        case "titulaire": return "Titulaire"
        case "suppleant": return "Suppléant"
        default: return "Qualité à préciser"
        }
    }

    public static func libelleFondement(_ f: String) -> String {
        switch f {
        case "election": return "Élu"
        case "designation": return "Désigné"
        case "de_droit": return "De droit"
        case "tirage_au_sort": return "Tiré au sort"
        default: return "Fondement à préciser"
        }
    }

    public static func libelleComposition(_ c: CompositionMobile) -> String {
        c.complete ? "Composition complète" : "Composition incomplète : \(c.vacants) siège(s) vacant(s)"
    }

    public static func libelleMandat(_ m: MandatMobile) -> String {
        let fin = m.closLe.map { "clos le \($0)" } ?? m.auPrevu.map { "jusqu'au \($0)" } ?? "sans fin prévue"
        return "\(libelleQualite(m.qualite)) · \(libelleFondement(m.fondement)) · depuis le \(m.du), \(fin)"
    }
}
