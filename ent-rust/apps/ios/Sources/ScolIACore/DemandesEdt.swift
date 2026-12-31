import Foundation

// Demandes d'emploi du temps des professeurs (socle 10, lot T13 ; EDT-180 à EDT-185), miroir de `DemandesEdt.kt`.
// Routes `GET /edt/demandes`, `GET /edt/demandes/file`, `POST /edt/demandes/{id}/annuler|echange|decision`. Le professeur suit ses
// demandes, retire celle qui n'est pas décidée et répond à l'échange qu'un collègue lui propose ; l'adjoint accepte ou refuse (motif
// obligatoire) la file. Le serveur refait tous les contrôles à l'acceptation. Le professeur dépose depuis un de ses cours d'un jour donné. Jamais en cache.

public struct DemandeEdt: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nature: String
    public let demandeurUserId: String
    public let nouveauJour: String?
    public let heureDebut: String?
    public let heureFin: String?
    public let collegueUserId: String?
    public let collegueAccepte: Bool?
    public let raison: String?
    public let etat: String
    public let decisionMotif: String?
    public let auto: Bool
    public let creeLe: String
    /// Lignes en clair du serveur : qui demande, quelle séance, quelle salle.
    public let precisions: [String]

    enum CodingKeys: String, CodingKey {
        case id, nature, demandeurUserId, nouveauJour, heureDebut, heureFin, collegueUserId, collegueAccepte, raison, etat, decisionMotif, auto, creeLe, precisions
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nature = try c.decode(String.self, forKey: .nature)
        demandeurUserId = try c.decode(String.self, forKey: .demandeurUserId)
        nouveauJour = try c.decodeIfPresent(String.self, forKey: .nouveauJour)
        heureDebut = try c.decodeIfPresent(String.self, forKey: .heureDebut)
        heureFin = try c.decodeIfPresent(String.self, forKey: .heureFin)
        collegueUserId = try c.decodeIfPresent(String.self, forKey: .collegueUserId)
        collegueAccepte = try c.decodeIfPresent(Bool.self, forKey: .collegueAccepte)
        raison = try c.decodeIfPresent(String.self, forKey: .raison)
        etat = try c.decode(String.self, forKey: .etat)
        decisionMotif = try c.decodeIfPresent(String.self, forKey: .decisionMotif)
        auto = try c.decodeIfPresent(Bool.self, forKey: .auto) ?? false
        creeLe = try c.decodeIfPresent(String.self, forKey: .creeLe) ?? ""
        precisions = try c.decodeIfPresent([String].self, forKey: .precisions) ?? []
    }

    public init(id: String, nature: String, demandeurUserId: String, nouveauJour: String? = nil, heureDebut: String? = nil,
                heureFin: String? = nil, collegueUserId: String? = nil, collegueAccepte: Bool? = nil, raison: String? = nil,
                etat: String, decisionMotif: String? = nil, auto: Bool = false, creeLe: String = "", precisions: [String] = []) {
        self.id = id; self.nature = nature; self.demandeurUserId = demandeurUserId; self.nouveauJour = nouveauJour
        self.heureDebut = heureDebut; self.heureFin = heureFin; self.collegueUserId = collegueUserId
        self.collegueAccepte = collegueAccepte; self.raison = raison; self.etat = etat; self.decisionMotif = decisionMotif
        self.auto = auto; self.creeLe = creeLe; self.precisions = precisions
    }
}

public struct ConflitDemandeEdt: Decodable, Equatable, Sendable {
    public let code: String
    public let dur: Bool
    public let nombre: Int64

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        code = try c.decode(String.self, forKey: .code)
        dur = try c.decodeIfPresent(Bool.self, forKey: .dur) ?? false
        nombre = try c.decodeIfPresent(Int64.self, forKey: .nombre) ?? 1
    }

    public init(code: String, dur: Bool = false, nombre: Int64 = 1) { self.code = code; self.dur = dur; self.nombre = nombre }
    enum Cles: String, CodingKey { case code, dur, nombre }
}

public struct ResultatDemandeEdt: Decodable, Equatable, Sendable {
    public let demande: DemandeEdt
    public let appliquee: Bool
    public let conflits: [ConflitDemandeEdt]

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        demande = try c.decode(DemandeEdt.self, forKey: .demande)
        appliquee = try c.decodeIfPresent(Bool.self, forKey: .appliquee) ?? false
        conflits = try c.decodeIfPresent([ConflitDemandeEdt].self, forKey: .conflits) ?? []
    }

    public init(demande: DemandeEdt, appliquee: Bool = false, conflits: [ConflitDemandeEdt] = []) {
        self.demande = demande; self.appliquee = appliquee; self.conflits = conflits
    }
    enum Cles: String, CodingKey { case demande, appliquee, conflits }
}

/// Séance réelle d'un jour (`GET /edt/seances-du-jour`) : ce qu'il faut pour la choisir.
public struct SeanceEdtJour: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let heureDebut: String
    public let heureFin: String
    public let classe: String
    public let classeId: String?
    public let matiereLibelle: String
    public let profUserId: String
    public let profNom: String?
    public let salle: String?
}

/// Salle proposée (`GET /salles`).
public struct SalleEdt: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct DepotDemandeEdtCorps: Encodable, Equatable, Sendable {
    public let nature: String
    public let seanceId: String
    public var nouveauJour: String?
    public var heureDebut: String?
    public var heureFin: String?
    public var lieuId: String?
    public var collegueSeanceId: String?
    public var raison: String?
}

struct DecisionDemandeEdtCorps: Encodable { let accepte: Bool; let motif: String? }
struct ReponseEchangeEdtCorps: Encodable { let accepte: Bool }

public extension ApiClient {
    func seancesEdtDuJour(_ jour: String, classeId: String? = nil, profUserId: String? = nil) async throws -> [SeanceEdtJour] {
        var chemin = "/edt/seances-du-jour?jour=\(seg(jour))"
        if let c = classeId { chemin += "&classe_id=\(seg(c))" }
        if let p = profUserId { chemin += "&prof_user_id=\(seg(p))" }
        return try await get(chemin)
    }

    func sallesEdt() async throws -> [SalleEdt] { try await get("/salles") }

    func deposerDemandeEdt(_ corps: DepotDemandeEdtCorps, cle: String? = nil) async throws -> ResultatDemandeEdt {
        try decoder(try await envoyer("POST", "/edt/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func mesDemandesEdt() async throws -> [DemandeEdt] { try await get("/edt/demandes") }

    /// La file de l'adjoint ; sans filtre, le serveur choisit l'état (en attente de l'adjoint).
    func fileDemandesEdt() async throws -> [DemandeEdt] { try await get("/edt/demandes/file") }

    func annulerDemandeEdt(_ id: String, cle: String? = nil) async throws -> DemandeEdt {
        try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/annuler", corps: Data("{}".utf8), cle: cle))
    }

    func repondreEchangeEdt(_ id: String, accepte: Bool, cle: String? = nil) async throws -> DemandeEdt {
        try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/echange", corps: try Self.encodeur.encode(ReponseEchangeEdtCorps(accepte: accepte)), cle: cle))
    }

    func deciderDemandeEdt(_ id: String, accepte: Bool, motif: String? = nil, cle: String? = nil) async throws -> ResultatDemandeEdt {
        try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/decision", corps: try Self.encodeur.encode(DecisionDemandeEdtCorps(accepte: accepte, motif: motif)), cle: cle))
    }
}

public extension Module {
    static let demandesEdt = Module(id: "demandesEdt", titre: "Demandes d'emploi du temps", ordre: 280, symbole: "calendar.badge.clock")
}

public enum DemandesEdt {
    /// Droits du serveur : `edt.demande_faire` (le professeur) ou `edt.demande_traiter` (l'adjoint). Affichage seulement.
    public static let declaration = DeclarationModule(.demandesEdt) { c in
        c.profil == .personnel && (c.a("edt.demande_faire") || c.a("edt.demande_traiter"))
    }

    public static let motifMax = 300
    public static let familleIntention = "edt-demande:"
    public static let aucune = "Aucune demande."
    public static let motifRequis = "Indiquez le motif du refus : le professeur le recevra."
    public static let retiree = "Demande retirée."
    public static let reponseEnvoyee = "Votre réponse est enregistrée."
    public static let refus = "Cette demande n'est plus à traiter ou vous n'avez pas le droit de la traiter."
    public static let echangeAFaire = "Échange accepté : les deux séances restent à déplacer dans l'emploi du temps, sur le web."
    public static let pasDeCours = "Vous n'avez pas de cours ce jour-là."
    public static let pasDeCoursCollegue = "Choisissez votre cours, puis un jour où un collègue a la classe."
    public static let naturesDepot = ["salle", "deplacement", "echange", "rattrapage"]

    public static func ligneSeance(_ s: SeanceEdtJour) -> String {
        var l = ["\(heureCourte(s.heureDebut))-\(heureCourte(s.heureFin))"]
        if !s.matiereLibelle.isEmpty { l.append(s.matiereLibelle) }
        if !s.classe.isEmpty { l.append(s.classe) }
        if let p = s.profNom { l.append(p) }
        if let salle = s.salle { l.append("salle \(salle)") }
        return l.joined(separator: " · ")
    }

    /// Ne garde que les champs de la nature choisie ; rend le corps à envoyer ou ce qui manque. Heures au format « HH:MM:SS ».
    public static func formerDepot(nature: String, seanceId: String?, nouveauJour: String, debut: String, fin: String,
                                   lieuId: String?, collegueSeanceId: String?, raison: String) -> (corps: DepotDemandeEdtCorps?, erreur: String?) {
        guard let seance = seanceId, !seance.isEmpty else { return (nil, "Choisissez le cours concerné.") }
        let r = String(raison.trimmingCharacters(in: .whitespacesAndNewlines).prefix(motifMax))
        var c = DepotDemandeEdtCorps(nature: nature, seanceId: seance, raison: r.isEmpty ? nil : r)
        switch nature {
        case "deplacement", "rattrapage":
            if nouveauJour.isEmpty || fin <= debut { return (nil, "Indiquez le jour, l'heure de début et l'heure de fin.") }
            c.nouveauJour = nouveauJour; c.heureDebut = debut; c.heureFin = fin
        case "salle":
            guard let l = lieuId else { return (nil, "Choisissez la salle.") }
            c.lieuId = l
        case "echange":
            guard let s = collegueSeanceId else { return (nil, "Choisissez le cours du collègue.") }
            c.collegueSeanceId = s
        default:
            return (nil, "Choisissez ce que vous demandez.")
        }
        return (c, nil)
    }

    public static func libelleDepot(_ r: ResultatDemandeEdt) -> String {
        if r.appliquee { return "Demande acceptée tout de suite : l'emploi du temps est à jour." }
        if r.conflits.isEmpty { return "Demande envoyée." }
        return "Demande envoyée, à examiner : \(r.conflits.map(libelleConflit).joined(separator: " ; "))."
    }

    public static func intentionDepot(_ c: DepotDemandeEdtCorps) -> String {
        "edt-demande:depot:\([c.nature, c.seanceId, c.nouveauJour, c.heureDebut, c.heureFin, c.lieuId, c.collegueSeanceId, c.raison].map { $0 ?? "" }.joined(separator: "\u{1F}"))"
    }

    public static func libelleNature(_ n: String) -> String {
        switch n {
        case "deplacement": return "Déplacement d'une séance"
        case "echange": return "Échange de séance avec un collègue"
        case "salle": return "Changement de salle"
        case "rattrapage": return "Séance de rattrapage"
        default: return "Demande"
        }
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "en_attente_collegue": return "En attente du collègue"
        case "en_attente_adjoint": return "En attente de l'adjoint"
        case "acceptee": return "Acceptée"
        case "refusee": return "Refusée"
        case "annulee": return "Retirée"
        default: return "État inconnu"
        }
    }

    private static func enAttente(_ d: DemandeEdt) -> Bool { d.etat == "en_attente_collegue" || d.etat == "en_attente_adjoint" }

    /// « 2027-01-12 » → « 12/01/2027 » ; un format inattendu est rendu tel quel.
    public static func dateFr(_ iso: String) -> String {
        let j = iso.prefix(10).split(separator: "-", omittingEmptySubsequences: false)
        return j.count == 3 && j[0].count == 4 ? "\(j[2])/\(j[1])/\(j[0])" : iso
    }

    /// « 10:00:00 » → « 10:00 ».
    public static func heureCourte(_ h: String) -> String { String(h.prefix(5)) }

    /// Une phrase qui dit ce qui est demandé (jamais d'identifiant brut affiché).
    public static func resume(_ d: DemandeEdt) -> String {
        var horaire = ""
        if let a = d.heureDebut, let b = d.heureFin { horaire = " de \(heureCourte(a)) à \(heureCourte(b))" }
        switch d.nature {
        case "deplacement", "rattrapage":
            if let j = d.nouveauJour { return "\(libelleNature(d.nature)) : le \(dateFr(j))\(horaire)" }
            return libelleNature(d.nature)
        case "salle": return "Changement de salle pour une séance"
        case "echange": return "Échange d'une séance avec celle d'un collègue"
        default: return libelleNature(d.nature)
        }
    }

    /// Le demandeur peut retirer sa demande tant qu'elle n'est pas décidée.
    public static func peutAnnuler(_ d: DemandeEdt, moi: String) -> Bool { d.demandeurUserId == moi && enAttente(d) }

    /// Le collègue peut répondre à l'échange qu'on lui propose.
    public static func peutRepondre(_ d: DemandeEdt, moi: String) -> Bool { d.etat == "en_attente_collegue" && d.collegueUserId == moi }

    /// Ce que le professeur doit faire en premier : les échanges qu'on lui propose, puis ses demandes en attente, puis le reste.
    public static func trier(_ l: [DemandeEdt], moi: String) -> [DemandeEdt] {
        func rang(_ d: DemandeEdt) -> Int { peutRepondre(d, moi: moi) ? 0 : (enAttente(d) ? 1 : 2) }
        return l.sorted { a, b in
            if rang(a) != rang(b) { return rang(a) < rang(b) }
            return a.creeLe > b.creeLe
        }
    }

    public static func libelleConflit(_ c: ConflitDemandeEdt) -> String {
        let base: String
        switch c.code {
        case "lieu_occupe": base = "la salle est déjà occupée"
        case "intervenant_occupe": base = "le professeur a déjà un cours à ce moment"
        case "public_occupe": base = "la classe ou le groupe a déjà un cours à ce moment"
        case "lieu_ferme", "lieu_indisponible": base = "la salle est fermée ou indisponible"
        case "capacite": base = "la salle est trop petite"
        default: base = "un contrôle de l'emploi du temps n'est pas satisfait"
        }
        let gravite = c.dur ? "Bloquant" : "À vérifier"
        return c.nombre > 1 ? "\(gravite) : \(base) (\(c.nombre) fois)" : "\(gravite) : \(base)"
    }

    /// Message après une décision de l'adjoint : appliquée, ou laissée en attente à cause des conflits.
    public static func libelleDecision(_ r: ResultatDemandeEdt) -> String {
        if r.demande.etat == "refusee" { return "Demande refusée : le professeur reçoit votre motif." }
        if r.appliquee { return "Demande acceptée : l'emploi du temps est mis à jour." }
        if r.demande.nature == "echange" && r.demande.etat == "acceptee" { return echangeAFaire }
        if !r.conflits.isEmpty { return "Demande non appliquée : elle reste en attente." }
        return "Décision enregistrée."
    }

    /// Un refus exige un motif (le serveur le contrôle aussi) ; rend le motif nettoyé ou l'erreur à afficher.
    public static func motifRefus(_ saisi: String) -> (motif: String?, erreur: String?) {
        let m = saisi.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        if m.isEmpty { return (nil, motifRequis) }
        if m.count > motifMax { return (nil, "Le motif ne peut pas dépasser \(motifMax) caractères.") }
        return (m, nil)
    }

    public static func intentionDecision(_ id: String, accepte: Bool, motif: String?) -> String { "edt-demande:decision:\(id):\(accepte)\u{1F}\(motif ?? "")" }
    public static func intentionAnnuler(_ id: String) -> String { "edt-demande:annuler:\(id)" }
    public static func intentionEchange(_ id: String, accepte: Bool) -> String { "edt-demande:echange:\(id):\(accepte)" }
}
