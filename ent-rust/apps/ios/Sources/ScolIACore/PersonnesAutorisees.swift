import Foundation

// Personnes autorisées et contacts d'urgence de l'enfant, côté famille (socle 4 ; MQ-211, MB8c), miroir de
// `PersonnesAutorisees.kt`. Sources : `ent-types/src/dossier.rs` (`ContactUrgenceDto`, `PersonneDto`),
// `ent-api/src/dossier.rs` (`GET /dossier/eleves/{id}/contacts`), migration 122 (`statut` : `valide` ou `propose`).
// **Lecture seule** : ajouter ou retirer une personne autorisée à récupérer l'enfant reste au guichet ou sur le web
// (confirmation par l'établissement). Le serveur juge qui peut lire. Jamais en cache hors ligne (coordonnées de tiers).

public struct PersonneContact: Decodable, Equatable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String?
    public let civilite: String?
    public let telephone: String?
    public let telephone2: String?
    public init(id: String, nom: String, prenom: String? = nil, civilite: String? = nil, telephone: String? = nil, telephone2: String? = nil) {
        self.id = id; self.nom = nom; self.prenom = prenom; self.civilite = civilite; self.telephone = telephone; self.telephone2 = telephone2
    }
}

/// `GET /dossier/eleves/{id}/contacts`. `statut` : `valide`, ou `propose` (saisi par un responsable, à valider).
public struct ContactEleve: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let personne: PersonneContact
    public let relation: String
    public let ordre: Int
    public let peutRecuperer: Bool
    public let statut: String
    public let commentaire: String?
    public init(id: String, personne: PersonneContact, relation: String = "", ordre: Int = 1, peutRecuperer: Bool = false, statut: String = "valide", commentaire: String? = nil) {
        self.id = id; self.personne = personne; self.relation = relation; self.ordre = ordre
        self.peutRecuperer = peutRecuperer; self.statut = statut; self.commentaire = commentaire
    }
    enum CodingKeys: String, CodingKey { case id, personne, relation, ordre, peutRecuperer, statut, commentaire }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        personne = try c.decode(PersonneContact.self, forKey: .personne)
        relation = try c.decodeIfPresent(String.self, forKey: .relation) ?? ""
        ordre = try c.decodeIfPresent(Int.self, forKey: .ordre) ?? 1
        peutRecuperer = try c.decodeIfPresent(Bool.self, forKey: .peutRecuperer) ?? false
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? "valide"
        commentaire = try c.decodeIfPresent(String.self, forKey: .commentaire)
    }
}

public enum PersonnesAutorisees {
    /// Aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/dossier/"

    public static let mentionWeb = "Pour ajouter ou retirer une personne autorisée à récupérer votre enfant, adressez-vous au secrétariat : l'établissement confirme chaque changement."

    public static func nom(_ c: ContactEleve) -> String {
        [c.personne.civilite, c.personne.prenom, c.personne.nom].compactMap { $0 }.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.joined(separator: " ")
    }

    /// Une personne n'est « autorisée à récupérer l'enfant » que si l'établissement a **validé** la saisie.
    public static func autorisee(_ c: ContactEleve) -> Bool { c.peutRecuperer && c.statut == "valide" }
    public static func enAttente(_ c: ContactEleve) -> Bool { c.statut == "propose" }

    public static func libelleStatut(_ c: ContactEleve) -> String {
        if enAttente(c) { return "En attente de confirmation par l'établissement" }
        if autorisee(c) { return "Autorisée à récupérer l'enfant" }
        return "Contact d'urgence seulement"
    }

    /// Personnes autorisées d'abord, puis par ordre d'appel, puis par nom (ordre stable).
    public static func ordonner(_ l: [ContactEleve]) -> [ContactEleve] {
        l.sorted { a, b in
            if autorisee(a) != autorisee(b) { return autorisee(a) }
            if a.ordre != b.ordre { return a.ordre < b.ordre }
            return nom(a).lowercased() < nom(b).lowercased()
        }
    }

    public static func nbAutorisees(_ l: [ContactEleve]) -> Int { l.filter(autorisee).count }

    /// Numéros à afficher, sans doublon ni vide.
    public static func telephones(_ c: ContactEleve) -> [String] {
        var vus = Set<String>()
        return [c.personne.telephone, c.personne.telephone2].compactMap { $0?.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && vus.insert($0).inserted }
    }

    public static func detail(_ c: ContactEleve) -> String {
        let r = c.relation.trimmingCharacters(in: .whitespaces)
        let rel = r.prefix(1).uppercased() + r.dropFirst()
        return [rel, libelleStatut(c)].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

public extension ApiClient {
    func contactsEleve(_ eleveId: String) async throws -> [ContactEleve] { try await get("/dossier/eleves/\(seg(eleveId))/contacts") }
}

// MARK: - Module (registre)

extension Module {
    /// Personnes autorisées et contacts d'urgence de l'enfant (socle 4), en lecture, pour la famille.
    public static let personnesAutorisees = Module(id: "personnesAutorisees", titre: "Personnes autorisées", ordre: 200, symbole: "person.badge.key")
}

extension DeclarationModule {
    public static let personnesAutorisees = DeclarationModule(.personnesAutorisees) { $0.profil == .famille }
}
