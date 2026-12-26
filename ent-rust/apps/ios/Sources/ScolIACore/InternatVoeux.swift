import Foundation

// « Internat : vœux de cohabitation » (socle 41, palier I8, côté famille), miroir d'`InternatVoeux.kt` : la famille d'un interne
// choisit jusqu'à trois camarades de classe avec qui partager une chambre. C'est un souhait : l'internat
// décide de la répartition.
// Routes : `GET /internat/rentree/voeux/famille/annees` (identifiant de l'année de répartition),
// `GET /internat/rentree/voeux/famille?annee_id=&eleve_id=` et `PUT /internat/rentree/voeux/famille`.
// Le serveur juge tout (lien parent-enfant, camarades de la même classe et internes, élèves protégés exclus, trois vœux au plus,
// pas de doublon) ; l'appli ne calcule aucune règle. Rien en cache hors ligne. Séparations, répartition et acceptation de
// chambre restent sur le web.

public struct VoeuxAnneeFamille: Decodable, Equatable, Sendable, Identifiable {
    public let anneeId: String
    public let libelle: String
    /// Jour de rentrée (date ISO).
    public let rentree: String
    public let eleveId: String
    public let prenom: String
    public var id: String { "\(eleveId)|\(anneeId)" }
    public init(anneeId: String, libelle: String, rentree: String, eleveId: String, prenom: String) {
        self.anneeId = anneeId; self.libelle = libelle; self.rentree = rentree; self.eleveId = eleveId; self.prenom = prenom
    }
}

public struct CamaradeVoeu: Decodable, Equatable, Sendable, Identifiable {
    public let eleveId: String
    public let prenom: String
    public let nom: String
    public var id: String { eleveId }
    public init(eleveId: String, prenom: String, nom: String) { self.eleveId = eleveId; self.prenom = prenom; self.nom = nom }
}

/// Ce que voit la famille : les camarades possibles et les choix actuels, du préféré au moins souhaité.
public struct VoeuxFamille: Decodable, Equatable, Sendable {
    public let camarades: [CamaradeVoeu]?
    public let choisis: [String]?
    public init(camarades: [CamaradeVoeu]? = [], choisis: [String]? = []) { self.camarades = camarades; self.choisis = choisis }
    public var tousCamarades: [CamaradeVoeu] { camarades ?? [] }
}

/// Corps de `PUT /internat/rentree/voeux/famille` : remplace les vœux de l'enfant pour l'année.
public struct VoeuxFamilleSaisie: Encodable, Equatable, Sendable {
    public let anneeId: String
    public let eleveId: String
    public let avec: [String]
    public init(anneeId: String, eleveId: String, avec: [String]) { self.anneeId = anneeId; self.eleveId = eleveId; self.avec = avec }
}

public extension Module {
    static let internatVoeux = Module(id: "internatVoeux", titre: "Internat : vœux de cohabitation", ordre: 175, symbole: "person.2")
}

public extension ApiClient {
    /// Années de répartition ouvertes aux vœux, par enfant interne du compte.
    func anneesVoeuxFamille() async throws -> [VoeuxAnneeFamille] { try await get(InternatVoeux.cheminAnnees) }

    /// Camarades proposés et choix actuels de l'enfant pour l'année.
    func voeuxFamille(_ anneeId: String, _ eleveId: String) async throws -> VoeuxFamille {
        try await get(InternatVoeux.cheminVoeux(anneeId, eleveId))
    }

    /// Remplace les vœux de l'enfant (trois au plus). `cle` : clé d'idempotence rejouée en cas de doute.
    func saisirVoeuxFamille(_ corps: VoeuxFamilleSaisie, cle: String? = nil) async throws -> VoeuxFamille {
        try decoder(try await envoyer("PUT", InternatVoeux.cheminVoeuxBase, corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum InternatVoeux {
    public static let declaration = DeclarationModule(.internatVoeux) { $0.profil == .famille }

    public static let cheminAnnees = "/internat/rentree/voeux/famille/annees"
    public static let cheminVoeuxBase = "/internat/rentree/voeux/famille"

    /// Trois vœux au plus : le serveur le revérifie ; l'appli n'en propose pas davantage.
    public static let maximum = 3

    public static let aucuneAnnee = "Aucun vœu de cohabitation n'est à saisir pour le moment."
    public static let aucunCamarade = "Aucun camarade de classe interne à proposer."
    public static let enregistre = "Les vœux sont enregistrés."
    public static let explication = "Choisissez jusqu'à trois camarades de classe avec qui votre enfant aimerait partager sa chambre. C'est un souhait : l'internat décide de la répartition."
    public static let mentionWeb = "Les demandes de séparation et l'acceptation de chambre se gèrent sur le web."

    public static func cheminVoeux(_ anneeId: String, _ eleveId: String) -> String {
        "\(cheminVoeuxBase)?annee_id=\(seg(anneeId))&eleve_id=\(seg(eleveId))"
    }

    /// « 2026-2027 · rentrée le 01/09/2026 ».
    public static func libelleAnnee(_ a: VoeuxAnneeFamille) -> String { "\(a.libelle) · rentrée le \(Sorties.date(a.rentree))" }

    /// Par rentrée, puis prénom, puis identifiants (ordre stable).
    public static func ordonner(_ l: [VoeuxAnneeFamille]) -> [VoeuxAnneeFamille] {
        l.sorted { a, b in
            if a.rentree != b.rentree { return a.rentree < b.rentree }
            if a.prenom != b.prenom { return a.prenom < b.prenom }
            if a.eleveId != b.eleveId { return a.eleveId < b.eleveId }
            return a.anneeId < b.anneeId
        }
    }

    /// « Camille Durand ».
    public static func nom(_ c: CamaradeVoeu) -> String { "\(c.prenom) \(c.nom)".trimmingCharacters(in: .whitespaces) }

    /// Nom d'un camarade d'après son identifiant ; un identifiant inconnu n'est jamais affiché.
    public static func nomDe(_ v: VoeuxFamille, _ id: String) -> String? { v.tousCamarades.first { $0.eleveId == id }.map(nom) }

    /// Les choix connus du serveur parmi les camarades proposés, dans leur ordre de préférence, sans doublon.
    public static func choixInitiaux(_ v: VoeuxFamille) -> [String] {
        let permis = Set(v.tousCamarades.map(\.eleveId))
        var vus = Set<String>()
        var out: [String] = []
        for id in v.choisis ?? [] where permis.contains(id) && !vus.contains(id) {
            vus.insert(id)
            out.append(id)
        }
        return Array(out.prefix(maximum))
    }

    public static func peutAjouter(_ choix: [String], _ id: String) -> Bool { !choix.contains(id) && choix.count < maximum }

    public static func ajouter(_ choix: [String], _ id: String) -> [String] { peutAjouter(choix, id) ? choix + [id] : choix }

    public static func retirer(_ choix: [String], _ id: String) -> [String] { choix.filter { $0 != id } }

    /// Remonte un choix d'un rang (plus souhaité) ; sans effet pour le premier ou un inconnu.
    public static func monter(_ choix: [String], _ id: String) -> [String] {
        guard let i = choix.firstIndex(of: id), i > 0 else { return choix }
        var c = choix
        c.swapAt(i, i - 1)
        return c
    }

    /// Camarades encore proposables : ni déjà choisis, ni au-delà du maximum.
    public static func proposables(_ v: VoeuxFamille, _ choix: [String]) -> [CamaradeVoeu] {
        choix.count >= maximum ? [] : v.tousCamarades.filter { !choix.contains($0.eleveId) }
    }

    /// Rien à enregistrer tant que le brouillon est celui du serveur.
    public static func modifie(_ v: VoeuxFamille, _ choix: [String]) -> Bool { choix != choixInitiaux(v) }

    /// « 1. Camille Durand » ; le rang suit l'ordre de préférence.
    public static func ligneChoix(_ v: VoeuxFamille, _ id: String, _ rang: Int) -> String { "\(rang). \(nomDe(v, id) ?? "Camarade")" }

    /// Résumé en une phrase de ce que la famille a choisi.
    public static func resume(_ v: VoeuxFamille, _ choix: [String]) -> String {
        if choix.isEmpty { return "Aucun vœu pour le moment." }
        return "Vœux : " + choix.enumerated().map { ligneChoix(v, $0.element, $0.offset + 1) }.joined(separator: " ; ")
    }

    public static func corps(_ a: VoeuxAnneeFamille, _ choix: [String]) -> VoeuxFamilleSaisie {
        VoeuxFamilleSaisie(anneeId: a.anneeId, eleveId: a.eleveId, avec: choix)
    }

    /// Intentions sœurs d'un enfant pour une année : après un succès, les clés des anciens choix sont oubliées.
    public static func famille(_ a: VoeuxAnneeFamille) -> String {
        "internat-voeux:\(a.eleveId):\(a.anneeId):"
    }

    public static func intention(_ a: VoeuxAnneeFamille, _ choix: [String]) -> String {
        famille(a) + choix.joined(separator: ",")
    }
}
