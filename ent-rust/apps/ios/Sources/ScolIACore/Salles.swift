import Foundation

// Réservation de salles (socle 19, lot AG3), miroir de `Salles.kt`. Sources : `ent-types/src/agenda.rs`,
// `ent-api/src/agenda.rs`, `ent-db/src/agenda_lieux.rs`. Le serveur décide de tout (droits, conflits dits par date,
// horizon, salles non réservables). Lectures sous `/agenda` : jamais en cache hors ligne.

public struct Salle: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { salleId }
    public let salleId: String
    public let libelle: String
    /// `toujours`, `sur_validation` ou `jamais`.
    public let mode: String
}

public struct Collegue: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { userId }
    public let userId: String
    public let nom: String
}

public struct ContexteSalles: Decodable, Equatable, Sendable {
    public let peutReserverPourCollegue: Bool
    public let collegues: [Collegue]
    /// Propositions du référentiel ; la saisie reste libre.
    public let matieres: [String]?
    public let classes: [String]?
}

public struct ReservationSalle: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let salleId: String
    public let salleLibelle: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let intitule: String
    public let statut: String
    public let demandeurNom: String?
    public let pourNom: String?
    public let classe: String?
    public let serieId: String?
    public let modifiable: Bool
    /// Demandeur ou bénéficiaire ; sinon (gestionnaire), annuler exige un motif.
    public let concerne: Bool?
}

public struct CoursSalle: Decodable, Equatable, Sendable {
    public let heureDebut: String
    public let heureFin: String
    public let classe: String
    public let matiere: String?
    public let professeur: String?
}

public struct PlageSalle: Decodable, Equatable, Sendable {
    public let heureDebut: String
    public let heureFin: String
}

public struct PlanningSalle: Decodable, Equatable, Sendable {
    public let reservations: [ReservationSalle]
    public let cours: [CoursSalle]
    public let indisponibles: [PlageSalle]
}

public struct SerieSalle: Encodable, Equatable, Sendable {
    public let joursSemaine: [Int]
    public let intervalleSemaines: Int
    public let au: String
}

/// Corps de `POST /agenda/reservations`.
public struct DemandeSalle: Encodable, Equatable, Sendable {
    public let salleId: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let intitule: String
    public var matiere: String?
    public var classe: String?
    public var pourUserId: String?
    public var serie: SerieSalle?
    public var confirmerPartiel: Bool = false
}

/// Corps de `POST /agenda/reservations/{id}/modifier` : un champ absent reste inchangé.
public struct DeplacementSalle: Encodable, Equatable, Sendable {
    public let salleId: String
    public let jour: String?
    public let heureDebut: String
    public let heureFin: String
    public let intitule: String
    public let portee: String?
}

public struct OccurrenceSalle: Decodable, Equatable, Sendable {
    public let jour: String
    public let conflit: String?
}

public struct RapportSalle: Decodable, Equatable, Sendable {
    public let ecrit: Bool
    public let occurrences: [OccurrenceSalle]
}

public struct SaisieSalle: Equatable, Sendable {
    public var salleId: String?
    public var jour: String
    public var debut: String
    public var fin: String
    public var intitule: String
    public var matiere: String = ""
    public var classe: String
    public var pourUserId: String?
    /// 0 : une seule date ; 1 ou 2 : toutes les 1 ou 2 semaines jusqu'au `jusquau`.
    public var semaines: Int
    public var jusquau: String

    public init(salleId: String? = nil, jour: String = "", debut: String = "14:00", fin: String = "15:00", intitule: String = "",
                classe: String = "", pourUserId: String? = nil, semaines: Int = 0, jusquau: String = "") {
        self.salleId = salleId; self.jour = jour; self.debut = debut; self.fin = fin; self.intitule = intitule
        self.classe = classe; self.pourUserId = pourUserId; self.semaines = semaines; self.jusquau = jusquau
    }
}

/// Corps de `POST /agenda/lieux/recherche`.
public struct RechercheSalle: Encodable, Equatable, Sendable {
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
}

/// Une salle libre sur le créneau ; `raisonLibre` dit pourquoi une salle de classe l'est, jamais un motif d'absence.
public struct SalleDispo: Decodable, Equatable, Identifiable, Sendable {
    public let salleId: String
    public let libelle: String
    public let capacite: Int?
    public let site: String?
    public let mode: String
    public let raisonLibre: String?
    public var id: String { salleId }
}

public enum SallesMobile {
    /// La recherche d'un créneau libre, ou `nil` si le jour ou les heures ne conviennent pas.
    public static func recherche(jour: String, debut: String, fin: String) -> RechercheSalle? {
        guard AgendaMobile.date(jour) != nil, fin > debut else { return nil }
        return RechercheSalle(jour: jour, heureDebut: debut + ":00", heureFin: fin + ":00")
    }

    public static func libelleDispo(_ s: SalleDispo) -> String {
        [s.site, s.capacite.map { "\($0) places" }, s.mode == "sur_validation" ? "sur validation" : nil, s.raisonLibre]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// Message à afficher, ou `nil` si la saisie peut partir.
    public static func erreur(_ s: SaisieSalle) -> String? {
        if s.salleId == nil { return "Choisissez la salle." }
        guard AgendaMobile.date(s.jour) != nil else { return "Indiquez le jour." }
        if s.fin <= s.debut { return "L'heure de fin doit suivre l'heure de début." }
        if s.intitule.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "Indiquez l'objet de la réservation." }
        if s.semaines > 0 && (AgendaMobile.date(s.jusquau) == nil || s.jusquau <= s.jour) { return "Indiquez jusqu'à quelle date répéter." }
        return nil
    }

    /// 1 = lundi … 7 = dimanche.
    static func jourSemaine(_ iso: String) -> Int {
        guard let d = AgendaMobile.date(iso) else { return 1 }
        return (AgendaMobile.calendrier.component(.weekday, from: d) + 5) % 7 + 1
    }

    /// À n'appeler qu'après `erreur(_:) == nil`.
    public static func demande(_ s: SaisieSalle) -> DemandeSalle {
        let classe = s.classe.trimmingCharacters(in: .whitespacesAndNewlines)
        let matiere = s.matiere.trimmingCharacters(in: .whitespacesAndNewlines)
        return DemandeSalle(
            salleId: s.salleId ?? "", jour: s.jour, heureDebut: s.debut + ":00", heureFin: s.fin + ":00",
            intitule: s.intitule.trimmingCharacters(in: .whitespacesAndNewlines), matiere: matiere.isEmpty ? nil : matiere,
            classe: classe.isEmpty ? nil : classe,
            pourUserId: s.pourUserId,
            serie: s.semaines > 0 ? SerieSalle(joursSemaine: [jourSemaine(s.jour)], intervalleSemaines: s.semaines, au: s.jusquau) : nil)
    }

    /// Une série se déplace d'horaire ou de salle, jamais de date.
    public static func deplacement(_ s: SaisieSalle, serie: Bool) -> DeplacementSalle {
        var saisie = s
        saisie.semaines = 0
        let d = demande(saisie)
        return DeplacementSalle(salleId: d.salleId, jour: serie ? nil : d.jour, heureDebut: d.heureDebut, heureFin: d.heureFin,
                                intitule: d.intitule, portee: serie ? "serie" : nil)
    }

    public static func datesLibres(_ r: RapportSalle) -> Int { r.ecrit ? 0 : r.occurrences.filter { $0.conflit == nil }.count }

    public static func resume(_ r: RapportSalle, deplacement: Bool = false) -> String {
        let conflits = r.occurrences.compactMap { o in o.conflit.map { "\(AgendaMobile.dateCourte(o.jour)) : \($0)" } }.joined(separator: " ; ")
        let libres = r.occurrences.filter { $0.conflit == nil }.count
        if !r.ecrit { return (deplacement ? "Rien n'est modifié" : "Rien n'est réservé") + " : " + conflits }
        if deplacement { return "Réservation modifiée." }
        if !conflits.isEmpty { return "\(libres) dates réservées ; non réservées : \(conflits)" }
        return libres > 1 ? "\(libres) dates réservées." : "Salle réservée."
    }

    /// Motif facultatif pour les siennes, obligatoire pour celle d'un autre (le serveur le revérifie).
    public static func erreurAnnulation(concerne: Bool, motif: String) -> String? {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        if !concerne && m.isEmpty { return "Indiquez le motif : il est communiqué à la personne concernée." }
        return m.count > 300 ? "Le motif dépasse 300 caractères." : nil
    }

    /// Les collègues dont le nom contient chaque mot cherché.
    public static func filtrerCollegues(_ collegues: [Collegue], _ recherche: String) -> [Collegue] {
        func plat(_ t: String) -> String {
            t.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: Locale(identifier: "fr_FR"))
                .replacingOccurrences(of: "-", with: " ")
        }
        let mots = plat(recherche).split(separator: " ")
        return collegues.filter { c in mots.allSatisfy { plat(c.nom).contains($0) } }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "demandee": return "En attente de validation"
        case "confirmee": return "Confirmée"
        case "refusee": return "Refusée"
        case "tombee": return "Annulée : le cours est rétabli"
        default: return "Annulée"
        }
    }

    public static func quand(_ r: ReservationSalle) -> String {
        "\(AgendaMobile.titreJour(r.jour)) · \(r.heureDebut.prefix(5))–\(r.heureFin.prefix(5))"
    }

    /// Le planning d'un jour : heures et ce qui occupe la salle, dans l'ordre ; `reservation` pour une réservation.
    public static func lignes(_ p: PlanningSalle) -> [(heures: String, titre: String, reservation: ReservationSalle?)] {
        func h(_ a: String, _ b: String) -> String { "\(a.prefix(5))–\(b.prefix(5))" }
        let cours: [(heures: String, titre: String, reservation: ReservationSalle?)] = p.cours.map { c in
            (heures: h(c.heureDebut, c.heureFin),
             titre: ["Cours", c.matiere ?? "", c.classe, c.professeur ?? ""].filter { !$0.isEmpty }.joined(separator: " · "),
             reservation: nil)
        }
        let reservations: [(heures: String, titre: String, reservation: ReservationSalle?)] = p.reservations.map { r in
            (heures: h(r.heureDebut, r.heureFin),
             titre: [r.intitule, r.pourNom ?? r.demandeurNom ?? "", r.classe ?? ""].filter { !$0.isEmpty }.joined(separator: " · "),
             reservation: r)
        }
        let indisponibles: [(heures: String, titre: String, reservation: ReservationSalle?)] = p.indisponibles.map { i in
            (heures: h(i.heureDebut, i.heureFin), titre: "Indisponible", reservation: nil)
        }
        return (cours + reservations + indisponibles).sorted { $0.heures < $1.heures }
    }
}

public extension ApiClient {
    func sallesLibres(_ r: RechercheSalle) async throws -> [SalleDispo] {
        try decoder(try await envoyer("POST", "/agenda/lieux/recherche", corps: try Self.encodeur.encode(r)))
    }

    func salles() async throws -> [Salle] { try await get("/agenda/lieux") }

    func contexteSalles() async throws -> ContexteSalles { try await get("/agenda/lieux/contexte") }

    func planningSalle(_ id: String, jour: String) async throws -> PlanningSalle {
        try await get("/agenda/lieux/\(seg(id))/planning?du=\(q(jour))&au=\(q(jour))")
    }

    func mesReservations(du: String, au: String) async throws -> [ReservationSalle] {
        try await get("/agenda/reservations?du=\(q(du))&au=\(q(au))")
    }

    func reserverSalle(_ d: DemandeSalle, cle: String? = nil) async throws -> RapportSalle {
        try decoder(try await envoyer("POST", "/agenda/reservations", corps: try Self.encodeur.encode(d), cle: cle))
    }

    func deplacerReservation(_ id: String, _ d: DeplacementSalle, cle: String? = nil) async throws -> RapportSalle {
        try decoder(try await envoyer("POST", "/agenda/reservations/\(seg(id))/modifier", corps: try Self.encodeur.encode(d), cle: cle))
    }

    func annulerReservation(_ id: String, serie: Bool = false, motif: String? = nil, cle: String? = nil) async throws {
        var corps = serie ? ["portee": "serie"] : [:]
        if let m = motif?.trimmingCharacters(in: .whitespacesAndNewlines), !m.isEmpty { corps["motif"] = m }
        _ = try await envoyer("POST", "/agenda/reservations/\(seg(id))/annuler",
                              corps: try Self.encodeur.encode(corps), cle: cle)
    }
}
