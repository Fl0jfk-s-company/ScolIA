import Foundation

// Sorties et voyages, côté famille et élève (socle 42 : voyages), miroir de `Sorties.kt`.
// Source : `ent-db/src/voyages_repo.rs` (`VoyageFamille`), `GET /voyages/famille` : les sorties ouvertes, prêtes, en cours
// ou rentrées où un enfant du compte est inscrit. **Lecture seule** : l'inscription, les autorisations signées et les
// paiements se font sur le web (D-003). Le serveur juge qui peut lire. Rien en cache hors ligne.

/// Une sortie vue par la famille : une ligne par enfant inscrit.
public struct SortieFamille: Decodable, Equatable, Sendable {
    public let sortieId: String
    public let titre: String
    /// Instants UTC (ISO 8601).
    public let debut: String
    public let fin: String
    public let destination: String
    public let destinationLibelle: String?
    public let pointRendezVous: String?
    public let etat: String
    public let enfantPrenom: String
    public let etatParticipant: String
    public init(sortieId: String, titre: String, debut: String, fin: String, destination: String = "proximite", destinationLibelle: String? = nil, pointRendezVous: String? = nil, etat: String, enfantPrenom: String, etatParticipant: String) {
        self.sortieId = sortieId; self.titre = titre; self.debut = debut; self.fin = fin; self.destination = destination
        self.destinationLibelle = destinationLibelle; self.pointRendezVous = pointRendezVous; self.etat = etat
        self.enfantPrenom = enfantPrenom; self.etatParticipant = etatParticipant
    }
    enum CodingKeys: String, CodingKey { case sortieId, titre, debut, fin, destination, destinationLibelle, pointRendezVous, etat, enfantPrenom, etatParticipant }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        sortieId = try c.decode(String.self, forKey: .sortieId)
        titre = try c.decode(String.self, forKey: .titre)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        destination = try c.decodeIfPresent(String.self, forKey: .destination) ?? "proximite"
        destinationLibelle = try c.decodeIfPresent(String.self, forKey: .destinationLibelle)
        pointRendezVous = try c.decodeIfPresent(String.self, forKey: .pointRendezVous)
        etat = try c.decode(String.self, forKey: .etat)
        enfantPrenom = try c.decode(String.self, forKey: .enfantPrenom)
        etatParticipant = try c.decode(String.self, forKey: .etatParticipant)
    }
}

extension SortieFamille: Identifiable {
    public var id: String { "\(sortieId)-\(enfantPrenom)" }
}

/// Une étape du programme (type : depart, depot, reprise, visite, hebergement, retour, reunion, autre).
public struct EtapeSortie: Decodable, Equatable, Sendable {
    public let type: String
    public let debut: String
    public let fin: String?
    public let lieu: String?
    public init(type: String, debut: String, fin: String? = nil, lieu: String? = nil) {
        self.type = type; self.debut = debut; self.fin = fin; self.lieu = lieu
    }
}

/// Détail d'une sortie pour la famille (`GET /voyages/famille/{id}`) : jamais la liste des participants, les coordonnées
/// des accompagnateurs ni les données d'autres élèves.
public struct DetailSortieFamille: Decodable, Equatable, Sendable {
    public let sortieId: String
    public let titre: String
    public let objectifs: String?
    public let nature: String
    public let destination: String
    public let pays: String?
    public let destinationLibelle: String?
    public let programmeLibelle: String?
    public let debut: String
    public let fin: String
    public let pointRendezVous: String?
    public let consignesTransport: String?
    public let etat: String
    /// Dernier jour d'inscription (date ISO).
    public let inscriptionLimite: String?
    public let paiementModalites: String?
    public let prixCentimes: Int64?
    public let chequesVacances: Bool
    public let placesRestantes: Int64?
    public let documentsDemandes: [String]
    public let etapes: [EtapeSortie]
    enum CodingKeys: String, CodingKey {
        case sortieId, titre, objectifs, nature, destination, pays, destinationLibelle, programmeLibelle, debut, fin
        case pointRendezVous, consignesTransport, etat, inscriptionLimite, paiementModalites, prixCentimes, chequesVacances, placesRestantes, documentsDemandes, etapes
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        sortieId = try c.decode(String.self, forKey: .sortieId)
        titre = try c.decode(String.self, forKey: .titre)
        objectifs = try c.decodeIfPresent(String.self, forKey: .objectifs)
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? "facultative"
        destination = try c.decodeIfPresent(String.self, forKey: .destination) ?? "proximite"
        pays = try c.decodeIfPresent(String.self, forKey: .pays)
        destinationLibelle = try c.decodeIfPresent(String.self, forKey: .destinationLibelle)
        programmeLibelle = try c.decodeIfPresent(String.self, forKey: .programmeLibelle)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        pointRendezVous = try c.decodeIfPresent(String.self, forKey: .pointRendezVous)
        consignesTransport = try c.decodeIfPresent(String.self, forKey: .consignesTransport)
        etat = try c.decode(String.self, forKey: .etat)
        inscriptionLimite = try c.decodeIfPresent(String.self, forKey: .inscriptionLimite)
        paiementModalites = try c.decodeIfPresent(String.self, forKey: .paiementModalites)
        prixCentimes = try c.decodeIfPresent(Int64.self, forKey: .prixCentimes)
        chequesVacances = try c.decodeIfPresent(Bool.self, forKey: .chequesVacances) ?? false
        placesRestantes = try c.decodeIfPresent(Int64.self, forKey: .placesRestantes)
        documentsDemandes = try c.decodeIfPresent([String].self, forKey: .documentsDemandes) ?? []
        etapes = try c.decodeIfPresent([EtapeSortie].self, forKey: .etapes) ?? []
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum Sorties {
    public static let prefixeChemins = "/voyages/"

    public static let mentionWeb = "L'inscription et les paiements se font sur le web ; les autorisations se signent dans « Sorties : autorisations »."

    private static func instant(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    private static func formateur(_ motif: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = motif
        return f
    }

    /// « 18/06/2026 à 08:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible.
    public static func dateHeure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        return "\(formateur("dd/MM/yyyy").string(from: d)) à \(formateur("HH:mm").string(from: d))"
    }

    /// Une journée : « 18/06/2026 de 08:30 à 17:00 » ; sinon « Du 18/06/2026 à 08:00 au 20/06/2026 à 18:00 ».
    public static func periode(_ debut: String, _ fin: String) -> String {
        guard let d = instant(debut), let f = instant(fin) else { return "\(dateHeure(debut)) → \(dateHeure(fin))" }
        let jour = formateur("dd/MM/yyyy")
        let heure = formateur("HH:mm")
        if jour.string(from: d) == jour.string(from: f) {
            return "\(jour.string(from: d)) de \(heure.string(from: d)) à \(heure.string(from: f))"
        }
        return "Du \(dateHeure(debut)) au \(dateHeure(fin))"
    }

    /// `2026-06-05` → `05/06/2026`.
    public static func date(_ iso: String) -> String {
        let d = iso.prefix(10).split(separator: "-")
        return d.count == 3 ? "\(d[2])/\(d[1])/\(d[0])" : iso
    }

    public static func libelleDestination(_ d: String) -> String {
        switch d {
        case "proximite": return "Sortie de proximité"
        case "france": return "En France"
        case "frontalier": return "Pays frontalier"
        case "etranger": return "À l'étranger"
        default: return d
        }
    }

    public static func libelleEtatSortie(_ e: String) -> String {
        switch e {
        case "ouverte": return "Inscriptions ouvertes"
        case "prete": return "Prête au départ"
        case "en_cours": return "En cours"
        case "rentree": return "Rentrée"
        default: return e
        }
    }

    public static func libelleParticipant(_ e: String) -> String {
        switch e {
        case "propose": return "Proposé : inscription à confirmer"
        case "inscrit": return "Inscrit"
        case "liste_attente": return "Sur liste d'attente"
        case "pret": return "Prêt pour le départ"
        case "bloque": return "Dossier à compléter"
        case "parti": return "Parti"
        case "absent_depart": return "Absent au départ"
        case "rentre": return "Rentré"
        case "remis": return "Remis à la famille"
        case "parti_seul_autorise": return "Rentre seul (autorisé)"
        case "exclu_disciplinaire": return "Exclu de la sortie"
        default: return e
        }
    }

    /// « 45,00 € » (centimes) ; « Prix non annoncé » sans prix.
    public static func prix(_ centimes: Int64?) -> String {
        guard let c = centimes else { return "Prix non annoncé" }
        return "\(c / 100),\(String(format: "%02d", Int(c % 100))) €"
    }

    public static func libelleDocument(_ code: String) -> String {
        switch code {
        case "autorisation_participation": return "Autorisation de participation"
        case "autorisation_soins": return "Autorisation de soins"
        case "droit_image": return "Droit à l'image"
        default: return code
        }
    }

    public static func libelleEtape(_ t: String) -> String {
        switch t {
        case "depart": return "Départ"
        case "depot": return "Dépose"
        case "reprise": return "Reprise"
        case "visite": return "Visite"
        case "hebergement": return "Hébergement"
        case "retour": return "Retour"
        case "reunion": return "Réunion"
        default: return "Étape"
        }
    }

    public static func ligneEtape(_ e: EtapeSortie) -> String {
        let lieu = (e.lieu?.trimmingCharacters(in: .whitespaces)).flatMap { $0.isEmpty ? nil : " · \($0)" } ?? ""
        return "\(dateHeure(e.debut)) · \(libelleEtape(e.type))\(lieu)"
    }

    public static func placesRestantes(_ n: Int64?) -> String? {
        guard let n else { return nil }
        if n <= 0 { return "Complet" }
        return n == 1 ? "1 place restante" : "\(n) places restantes"
    }

    /// Lignes du détail, dans l'ordre d'affichage (les parties absentes sont omises).
    public static func lignesDetail(_ d: DetailSortieFamille) -> [String] {
        func net(_ s: String?) -> String? {
            guard let t = s?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else { return nil }
            return t
        }
        var r = [periode(d.debut, d.fin)]
        r.append((net(d.destinationLibelle) ?? libelleDestination(d.destination)) + (net(d.pays).map { " (\($0))" } ?? ""))
        r.append(d.nature == "obligatoire" ? "Sortie obligatoire" : "Sortie facultative")
        if let o = net(d.objectifs) { r.append("Objectifs : \(o)") }
        if let p = net(d.programmeLibelle) { r.append("Programme : \(p)") }
        if let p = net(d.pointRendezVous) { r.append("Rendez-vous : \(p)") }
        if let t = net(d.consignesTransport) { r.append("Transport : \(t)") }
        r.append("Coût : \(prix(d.prixCentimes))" + (d.chequesVacances ? " (chèques-vacances acceptés)" : ""))
        if let p = net(d.paiementModalites) { r.append("Paiement : \(p)") }
        if let l = d.inscriptionLimite { r.append("Inscriptions jusqu'au \(date(l))") }
        if let p = placesRestantes(d.placesRestantes) { r.append(p) }
        if !d.documentsDemandes.isEmpty { r.append("Documents demandés : " + d.documentsDemandes.map(libelleDocument).joined(separator: ", ")) }
        return r
    }

    /// Par date de départ, puis par prénom (ordre stable à égalité).
    public static func ordonner(_ l: [SortieFamille]) -> [SortieFamille] {
        l.enumerated().sorted { a, b in
            let da = instant(a.element.debut) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.debut) ?? Date(timeIntervalSince1970: 0)
            if da != db { return da < db }
            if a.element.enfantPrenom != b.element.enfantPrenom { return a.element.enfantPrenom < b.element.enfantPrenom }
            return a.offset < b.offset
        }.map(\.element)
    }

    /// Titre de la ligne : « Titre — Prénom ».
    public static func titre(_ s: SortieFamille) -> String { "\(s.titre) — \(s.enfantPrenom)" }

    /// Période, destination et état de la sortie, en une ligne.
    public static func detail(_ s: SortieFamille) -> String {
        let libre = s.destinationLibelle?.trimmingCharacters(in: .whitespaces) ?? ""
        let lieu = libre.isEmpty ? libelleDestination(s.destination) : libre
        return "\(periode(s.debut, s.fin)) · \(lieu) · \(libelleEtatSortie(s.etat))"
    }

    /// Rendez-vous et situation de l'enfant, en lignes courtes.
    public static func complements(_ s: SortieFamille) -> [String] {
        var r: [String] = []
        if let p = s.pointRendezVous?.trimmingCharacters(in: .whitespaces), !p.isEmpty { r.append("Rendez-vous : \(p)") }
        if s.destination != "proximite" { r.append(libelleDestination(s.destination)) }
        r.append("\(s.enfantPrenom) : \(libelleParticipant(s.etatParticipant))")
        return r
    }
}

public extension ApiClient {
    /// `GET /voyages/famille` : les sorties des enfants du compte (ou de l'élève lui-même).
    func sortiesFamille() async throws -> [SortieFamille] { try await get("/voyages/famille") }
    /// `GET /voyages/famille/{id}` : le détail limité aux champs famille ; « introuvable » hors lien parent-enfant.
    func detailSortieFamille(_ sortieId: String) async throws -> DetailSortieFamille { try await get("/voyages/famille/\(seg(sortieId))") }
}

// MARK: - Module (registre)

extension Module {
    /// Sorties et voyages (socle 42) : sorties où l'enfant est inscrit ; lecture, pour les élèves et les familles.
    public static let sorties = Module(id: "sorties", titre: "Sorties et voyages", ordre: 202, symbole: "bus")
}

extension DeclarationModule {
    public static let sorties = DeclarationModule(.sorties) { $0.profil == .famille || $0.profil == .eleve }
}
