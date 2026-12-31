import Foundation

// Rencontres parents-professeurs (socle 8, S28), miroir de `Rencontres.kt`. Sources : `ent-db/src/rencontres.rs`,
// `ent-api/src/communication_s28.rs` (`/famille/rencontres`, `/famille/rencontres/{id}/enfants/{eleve_id}/creneaux`,
// `/rencontres/creneaux/{id}/reserver|annuler`). Le serveur décide de tout (rencontre ouverte, un seul rendez-vous par
// heure, créneau déjà pris) ; l'organisation, le planning et la présence restent sur le web (D-003). Jamais le nom ni
// l'enfant d'une autre famille dans ces données.

/// `GET /famille/rencontres` : une rencontre ouverte pour un enfant de la famille.
public struct RencontreFamille: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { rencontreId + eleveId }
    public let rencontreId: String
    public let titre: String
    public let classeLibelle: String
    public let eleveId: String
    public let elevePrenom: String
    public init(rencontreId: String, titre: String, classeLibelle: String = "", eleveId: String, elevePrenom: String = "") {
        self.rencontreId = rencontreId; self.titre = titre; self.classeLibelle = classeLibelle; self.eleveId = eleveId; self.elevePrenom = elevePrenom
    }
    enum CodingKeys: String, CodingKey { case rencontreId, titre, classeLibelle, eleveId, elevePrenom }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        rencontreId = try c.decode(String.self, forKey: .rencontreId)
        titre = try c.decode(String.self, forKey: .titre)
        classeLibelle = try c.decodeIfPresent(String.self, forKey: .classeLibelle) ?? ""
        eleveId = try c.decode(String.self, forKey: .eleveId)
        elevePrenom = try c.decodeIfPresent(String.self, forKey: .elevePrenom) ?? ""
    }
}

/// Un créneau tel que le voit la famille. `etat` : `libre`, `reserve_par_moi`, `reserve_pour_cet_enfant` ou `indisponible`.
public struct CreneauVu: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let debut: String
    public let fin: String
    public let etat: String
    public let enVisio: Bool
    public init(id: String, debut: String, fin: String, etat: String, enVisio: Bool = false) { self.id = id; self.debut = debut; self.fin = fin; self.etat = etat; self.enVisio = enVisio }
    enum CodingKeys: String, CodingKey { case id, debut, fin, etat, enVisio }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        etat = try c.decode(String.self, forKey: .etat)
        enVisio = try c.decodeIfPresent(Bool.self, forKey: .enVisio) ?? false
    }
}

/// `GET /famille/rencontres/{id}/enfants/{eleve_id}/creneaux` : un enseignant de la classe et ses créneaux.
public struct EnseignantCreneaux: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { enseignantUserId }
    public let enseignantUserId: String
    public let nom: String
    public let matieres: String
    public let creneaux: [CreneauVu]
    public init(enseignantUserId: String, nom: String, matieres: String = "", creneaux: [CreneauVu] = []) {
        self.enseignantUserId = enseignantUserId; self.nom = nom; self.matieres = matieres; self.creneaux = creneaux
    }
    enum CodingKeys: String, CodingKey { case enseignantUserId, nom, matieres, creneaux }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        enseignantUserId = try c.decode(String.self, forKey: .enseignantUserId)
        nom = try c.decode(String.self, forKey: .nom)
        matieres = try c.decodeIfPresent(String.self, forKey: .matieres) ?? ""
        creneaux = try c.decodeIfPresent([CreneauVu].self, forKey: .creneaux) ?? []
    }
}

/// Réponse de `POST /rencontres/creneaux/{id}/reserver` et `.../annuler` : le créneau après l'opération.
public struct RendezVous: Decodable, Equatable, Sendable {
    public let creneauId: String
    public let rencontreId: String
    public let enseignantUserId: String
    public let enseignantNom: String?
    public let debut: String
    public let fin: String
    /// `libre` ou `reserve`.
    public let statut: String
    public init(creneauId: String, rencontreId: String, enseignantUserId: String, enseignantNom: String? = nil, debut: String, fin: String, statut: String) {
        self.creneauId = creneauId; self.rencontreId = rencontreId; self.enseignantUserId = enseignantUserId
        self.enseignantNom = enseignantNom; self.debut = debut; self.fin = fin; self.statut = statut
    }
}

/// Un rendez-vous de la famille avec l'enseignant qui le porte.
public struct MonRendezVous: Equatable, Identifiable, Sendable {
    public var id: String { creneau.id }
    public let enseignant: EnseignantCreneaux
    public let creneau: CreneauVu
}

struct ReserverBody: Encodable { let eleveId: String }

public extension Module {
    /// Rencontres parents-professeurs : la famille réserve et annule un créneau avec chaque enseignant. Famille seulement.
    static let rencontres = Module(id: "rencontres", titre: "Rencontres", ordre: 190, symbole: "person.2.badge.clock")
}

public let declarationRencontres = DeclarationModule(.rencontres) { $0.profil == .famille }

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour toute règle.
public enum Rencontres {
    public static let etatLibre = "libre"
    public static let etatMien = "reserve_par_moi"
    public static let etatAutreResponsable = "reserve_pour_cet_enfant"
    public static let etatIndisponible = "indisponible"

    /// Après une erreur de transport l'issue est incertaine : rouvrir la liste dit si le rendez-vous est pris.
    public static let messageCoupure = "La connexion a échoué : le rendez-vous n'est peut-être pas enregistré. Réessayez (il ne sera pas pris deux fois) ou rouvrez la liste des créneaux pour vérifier."

    public static func reserverPossible(_ c: CreneauVu) -> Bool { c.etat == etatLibre }
    public static func annulerPossible(_ c: CreneauVu) -> Bool { c.etat == etatMien }

    /// Créneaux utiles à l'écran : l'indisponible (pris par une autre famille ou bloqué) n'apporte rien et n'est pas listé.
    public static func visibles(_ e: EnseignantCreneaux) -> [CreneauVu] {
        e.creneaux.filter { $0.etat != etatIndisponible }.sorted { $0.debut < $1.debut }
    }

    /// Mes rendez-vous de la rencontre, dans l'ordre du temps : un résumé en tête d'écran.
    public static func mesRendezVous(_ l: [EnseignantCreneaux]) -> [MonRendezVous] {
        l.flatMap { e in e.creneaux.filter { $0.etat == etatMien }.map { MonRendezVous(enseignant: e, creneau: $0) } }
            .sorted { $0.creneau.debut < $1.creneau.debut }
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "libre": return "Libre"
        case "reserve_par_moi": return "Votre rendez-vous"
        case "reserve_pour_cet_enfant": return "Réservé par l'autre responsable"
        case "indisponible": return "Indisponible"
        default: return etat
        }
    }

    /// `28/11/2026 à 17h30 – 17h45` ; brut si illisible.
    public static func libelleCreneau(_ c: CreneauVu, fuseau: TimeZone = .current) -> String {
        let debut = Individu.dateHeure(c.debut, fuseau: fuseau)
        let fin = Individu.dateHeure(c.fin, fuseau: fuseau)
        // Même jour : on n'écrit pas la date deux fois.
        if debut.prefix(10) == fin.prefix(10) && debut.count == fin.count, let r = fin.range(of: "à ") {
            return "\(debut) – \(fin[r.upperBound...])"
        }
        return "\(debut) – \(fin)"
    }

    public static func libelleRendezVous(_ e: EnseignantCreneaux, _ c: CreneauVu, fuseau: TimeZone = .current) -> String {
        "\(e.nom) · \(libelleCreneau(c, fuseau: fuseau))"
    }

    public static func libelleResultat(_ r: RendezVous) -> String {
        r.statut == "reserve" ? "Rendez-vous enregistré avec \(r.enseignantNom ?? "l'enseignant")." : "Rendez-vous annulé."
    }

    /// Intentions d'écriture (idempotence) : même créneau, même enfant, même intention tant que l'issue est incertaine.
    public static func intentionReserver(creneauId: String, eleveId: String) -> String { "rencontre-reserver:\(creneauId):\(eleveId)" }
    public static func intentionAnnuler(creneauId: String) -> String { "rencontre-annuler:\(creneauId)" }
}

// MARK: - Appels

public extension ApiClient {
    func rencontresFamille() async throws -> [RencontreFamille] { try await get("/famille/rencontres") }

    func creneauxRencontre(_ rencontreId: String, eleveId: String) async throws -> [EnseignantCreneaux] {
        try await get("/famille/rencontres/\(seg(rencontreId))/enfants/\(seg(eleveId))/creneaux")
    }

    /// `cle` : même clé pour le même rendez-vous tant que l'issue est incertaine (voir `ClesIntention`).
    func reserverCreneau(_ creneauId: String, eleveId: String, cle: String? = nil) async throws -> RendezVous {
        try decoder(try await envoyer("POST", "/rencontres/creneaux/\(seg(creneauId))/reserver", corps: try Self.encodeur.encode(ReserverBody(eleveId: eleveId)), cle: cle))
    }

    /// Une famille n'a pas de motif à donner : le corps est vide et le serveur ignore tout motif d'une famille.
    func annulerCreneau(_ creneauId: String, cle: String? = nil) async throws -> RendezVous {
        try decoder(try await envoyer("POST", "/rencontres/creneaux/\(seg(creneauId))/annuler", corps: Data("{}".utf8), cle: cle))
    }
}
