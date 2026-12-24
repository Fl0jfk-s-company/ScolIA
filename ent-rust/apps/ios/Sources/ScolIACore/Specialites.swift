import Foundation

// Découverte des spécialités : l'élève ou son responsable choisit ses créneaux puis valide. Miroir de `Specialites.kt`.
// Le serveur juge places, doublons, chevauchements, date limite et lien de la famille. Décodé avec `.convertFromSnakeCase`.

public struct CreneauSpecialite: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let specialite: String
    public let animateur: String
    public let salle: String
    public let jour: String
    public let debut: String
    public let fin: String
    public let places: Int
    public let pris: Int
    public init(id: String, specialite: String, animateur: String = "", salle: String = "", jour: String, debut: String, fin: String, places: Int, pris: Int) {
        self.id = id; self.specialite = specialite; self.animateur = animateur; self.salle = salle
        self.jour = jour; self.debut = debut; self.fin = fin; self.places = places; self.pris = pris
    }
}

public struct EleveSpecialites: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let classe: String
    public let choisis: [String]
    public let valide: Bool
    public var id: String { eleveId }
    public init(eleveId: String, nom: String, classe: String, choisis: [String] = [], valide: Bool = false) {
        self.eleveId = eleveId; self.nom = nom; self.classe = classe; self.choisis = choisis; self.valide = valide
    }
}

public struct CampagneSpecialites: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let description: String
    public let minChoix: Int
    public let maxChoix: Int
    public let limite: String?
    public let ouverte: Bool
    public let creneaux: [CreneauSpecialite]
    public let eleves: [EleveSpecialites]
    public init(id: String, titre: String, description: String = "", minChoix: Int, maxChoix: Int, limite: String? = nil,
                ouverte: Bool = false, creneaux: [CreneauSpecialite] = [], eleves: [EleveSpecialites] = []) {
        self.id = id; self.titre = titre; self.description = description; self.minChoix = minChoix; self.maxChoix = maxChoix
        self.limite = limite; self.ouverte = ouverte; self.creneaux = creneaux; self.eleves = eleves
    }
}

public struct EcranSpecialitesDonnees: Decodable, Equatable, Sendable {
    public let campagnes: [CampagneSpecialites]
}

struct ChoixSpecialiteBody: Encodable, Sendable {
    let eleveId: String
    let creneauId: String
    enum CodingKeys: String, CodingKey { case eleveId = "eleve_id", creneauId = "creneau_id" }
}

struct ValidationSpecialitesBody: Encodable, Sendable {
    let eleveId: String
    let valider: Bool
    enum CodingKeys: String, CodingKey { case eleveId = "eleve_id", valider }
}

public extension Module {
    static let specialites = Module(id: "specialites", titre: "Spécialités", ordre: 168, symbole: "list.bullet")
}

public extension ApiClient {
    func specialites() async throws -> EcranSpecialitesDonnees { try await get("/specialites") }

    func choisirSpecialite(_ eleve: String, creneau: String, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(ChoixSpecialiteBody(eleveId: eleve, creneauId: creneau))
        _ = try await envoyer("POST", "/specialites/choix", corps: corps, cle: cle)
    }

    func retirerSpecialite(_ eleve: String, creneau: String, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(ChoixSpecialiteBody(eleveId: eleve, creneauId: creneau))
        _ = try await envoyer("POST", "/specialites/choix/retrait", corps: corps, cle: cle)
    }

    func validerSpecialites(_ campagne: String, eleve: String, valider: Bool, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(ValidationSpecialitesBody(eleveId: eleve, valider: valider))
        _ = try await envoyer("POST", "/specialites/campagnes/\(seg(campagne))/validation", corps: corps, cle: cle)
    }
}

public enum Specialites {
    /// Élève et famille seulement ; le serveur reste seul juge de chaque appel.
    public static let declaration = DeclarationModule(.specialites) { c in
        c.profil == .eleve || c.profil == .famille
    }

    /// « Mathématiques, 25/01 de 09:00 à 10:00, B12, Mme Martin ».
    public static func libelle(_ c: CreneauSpecialite) -> String {
        let p = c.jour.split(separator: "-")
        let jour = p.count == 3 ? "\(p[2])/\(p[1])" : c.jour
        return [c.specialite, "\(jour) de \(c.debut) à \(c.fin)", c.salle, c.animateur].filter { !$0.isEmpty }.joined(separator: ", ")
    }

    public static func places(_ c: CreneauSpecialite) -> String { c.places <= c.pris ? "complet" : "\(c.places - c.pris) place(s)" }

    /// La validation n'est proposée qu'une fois le minimum atteint.
    public static func validable(_ c: CampagneSpecialites, _ e: EleveSpecialites) -> Bool {
        c.ouverte && !e.valide && e.choisis.count >= c.minChoix
    }

    /// Créneaux encore proposables à l'élève (le serveur juge doublons et chevauchements).
    public static func proposables(_ c: CampagneSpecialites, _ e: EleveSpecialites) -> [CreneauSpecialite] {
        guard c.ouverte, !e.valide, e.choisis.count < c.maxChoix else { return [] }
        return c.creneaux.filter { !e.choisis.contains($0.id) && $0.pris < $0.places }
    }
}
