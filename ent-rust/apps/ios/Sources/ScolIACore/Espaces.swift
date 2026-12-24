import Foundation

// Espaces de travail des personnels (socle 32), miroir de `Espaces.kt`. Le mobile couvre le quotidien : parcourir,
// enregistrer un fichier, en envoyer un, créer un dossier, partager avec un collègue. Versions, corbeille et membres
// restent sur le web. Le serveur reste juge ; les fichiers ne sont jamais mis en cache hors ligne.

public struct EspaceTravail: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let typeEspace: String
    public let libelle: String
    public let nbMembres: Int

    enum CodingKeys: String, CodingKey { case id, libelle; case typeEspace = "type_espace"; case nbMembres = "nb_membres" }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        libelle = try c.decode(String.self, forKey: .libelle)
        typeEspace = try c.decodeIfPresent(String.self, forKey: .typeEspace) ?? ""
        nbMembres = try c.decodeIfPresent(Int.self, forKey: .nbMembres) ?? 0
    }
}

public struct DossierEspace: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let nom: String
    public let nbElements: Int

    enum CodingKeys: String, CodingKey { case id, nom; case nbElements = "nb_elements" }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nom = try c.decode(String.self, forKey: .nom)
        nbElements = try c.decodeIfPresent(Int.self, forKey: .nbElements) ?? 0
    }
}

public struct FichierEspace: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let nom: String
    /// `analyse` tant que l'antivirus n'a pas rendu son verdict.
    public let etat: String
    public let auteurNom: String
    public let taille: Int?

    enum CodingKeys: String, CodingKey { case id, nom, etat, taille; case auteurNom = "auteur_nom" }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nom = try c.decode(String.self, forKey: .nom)
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
        auteurNom = try c.decodeIfPresent(String.self, forKey: .auteurNom) ?? ""
        taille = try c.decodeIfPresent(Int.self, forKey: .taille)
    }
}

public struct ContenuEspace: Decodable, Sendable {
    public let dossiers: [DossierEspace]
    public let elements: [FichierEspace]
    public let peutEcrire: Bool
    public let role: String?

    enum CodingKeys: String, CodingKey { case dossiers, elements, role; case peutEcrire = "peut_ecrire" }
}

public struct CollegueEspace: Decodable, Identifiable, Sendable, Equatable {
    public let personneId: String
    public let nomAffiche: String
    public let fonction: String?
    public var id: String { personneId }

    enum CodingKeys: String, CodingKey { case fonction; case personneId = "personne_id"; case nomAffiche = "nom_affiche" }
}

struct LienEspace: Decodable { let url: String; let nom: String }

struct DepotEspace: Decodable {
    let reservationId: String
    let url: String
    let enTetes: [[String]]

    enum CodingKeys: String, CodingKey { case url; case reservationId = "reservation_id"; case enTetes = "en_tetes" }
}

public enum Espaces {
    /// Plafond d'envoi depuis le téléphone (le serveur accepte 64 Mo depuis le web).
    public static let tailleMax = 25 * 1024 * 1024

    /// Message à afficher, ou `nil` si le fichier peut partir.
    public static func refus(nom: String, taille: Int) -> String? {
        let ext = (nom as NSString).pathExtension.lowercased()
        if ["doc", "xls", "ppt"].contains(ext) {
            return "L'ancien format .\(ext) n'est pas accepté. Enregistrez-le en .\(ext)x."
        }
        if taille == 0 { return "Ce fichier est vide." }
        if taille > tailleMax { return "Ce fichier dépasse 25 Mo : envoyez-le depuis le site." }
        return nil
    }

    public static func tailleLisible(_ octets: Int) -> String {
        if octets >= 1_000_000 { return "\((octets + 500_000) / 1_000_000) Mo" }
        if octets >= 1_000 { return "\((octets + 500) / 1_000) Ko" }
        return "\(octets) octets"
    }

    public static func detail(_ f: FichierEspace) -> String {
        [f.taille.map(tailleLisible), f.auteurNom.isEmpty ? nil : f.auteurNom,
         f.etat == "analyse" ? "vérification antivirus en cours" : nil]
            .compactMap { $0 }.joined(separator: " · ")
    }
}

public extension ApiClient {
    func espaces() async throws -> [EspaceTravail] { try await get("/espaces") }

    /// Crée « Mon espace » à la première visite, sinon le rend.
    func ouvrirMonEspace() async throws -> EspaceTravail { try await post("/espaces/mon-espace", [:]) }

    func contenuEspace(_ espaceId: String, dossier: String? = nil) async throws -> ContenuEspace {
        let suite = dossier.map { "?dossier_id=\(q($0))" } ?? ""
        return try await get("/espaces/\(seg(espaceId))/contenu\(suite)")
    }

    func creerDossierEspace(_ espaceId: String, parent: String?, nom: String, cle: String? = nil) async throws -> DossierEspace {
        var corps = ["nom": nom.trimmingCharacters(in: .whitespacesAndNewlines)]
        if let p = parent { corps["parent_id"] = p }
        return try await post("/espaces/\(seg(espaceId))/dossiers", corps, cle: cle)
    }

    func octetsFichierEspace(_ elementId: String) async throws -> Data {
        let lien: LienEspace = try await get("/espaces/elements/\(seg(elementId))/telechargement")
        return try await octetsSignes(lien.url)
    }

    /// Réservation, envoi direct à l'adresse signée, validation. Un nom déjà pris donne un second fichier « (2) » : le
    /// téléphone n'écrase jamais rien.
    func envoyerFichierEspace(_ espaceId: String, dossier: String?, nom: String, mime: String?, octets: Data) async throws {
        var demande: [String: Any] = ["nom": nom, "taille": octets.count, "si_existe": "nouveau_fichier"]
        if let d = dossier { demande["dossier_id"] = d }
        if let m = mime { demande["mime"] = m }
        let brut = try await envoyer("POST", "/espaces/\(seg(espaceId))/depots",
                                     corps: try JSONSerialization.data(withJSONObject: demande))
        let depot = try JSONDecoder().decode(DepotEspace.self, from: brut)
        let entetes = depot.enTetes.compactMap { $0.count == 2 ? ($0[0], $0[1]) : nil }
        try await envoyerOctetsSignes(depot.url, entetesSignes: entetes, octets)
        _ = try await envoyer("POST", "/espaces/depots/\(seg(depot.reservationId))/finaliser", corps: nil)
    }

    func colleguesEspace(_ recherche: String) async throws -> [CollegueEspace] {
        try await get("/espaces/collegues?q=\(q(recherche.trimmingCharacters(in: .whitespaces)))")
    }

    /// `droit` : `lecture` ou `ecriture`.
    func partagerFichierEspace(_ elementId: String, personne: String, droit: String, cle: String? = nil) async throws {
        let corps: [String: Any] = [
            "element_id": elementId,
            "destinataires": [["destinataire_personne_id": personne, "droit": droit]],
        ]
        _ = try await envoyer("POST", "/espaces/partages", corps: try JSONSerialization.data(withJSONObject: corps), cle: cle)
    }
}

// MARK: - Module (registre)

extension Module {
    /// Espaces de travail (personnels ayant `espaces.utiliser`).
    public static let espaces = Module(id: "espaces", titre: "Mes espaces", ordre: 211, symbole: "folder")
}

extension DeclarationModule {
    public static let espaces = DeclarationModule(.espaces) { $0.profil == .personnel && $0.a("espaces.utiliser") }
}
