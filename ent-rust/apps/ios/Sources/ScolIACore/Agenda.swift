import Foundation

// Agenda (socle 19), cahier « à faire » (socle 20), changements d'emploi du temps (socle 10), miroir de `Agenda.kt`.
// Sources : `ent-types/src/agenda.rs`, `ent-api/src/agenda.rs`, `ent-types/src/cahier.rs`, `ent-api/src/cahier.rs`,
// `ent-db/src/edt_remplacement.rs`, `ent-api/src/edt_s2.rs`. Le serveur décide de tout : l'agenda est déjà minimisé pour son
// lecteur (R-AG5). Aucune de ces lectures ne passe par le cache hors ligne (rendez-vous, convocations : vie privée).

/// Un élément de la vue agenda. `source` : `evenements`, `rendez_vous`, `edt`, `calendrier`, `sorties`, `echeances`…
public struct ElementAgenda: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { (identifiant ?? "") + source + jour + titre + (heureDebut ?? "") }
    public let source: String
    /// Identifiant dans la source (clé JSON `id`).
    public let identifiant: String?
    public let titre: String
    public let jour: String
    public let jourFin: String?
    public let heureDebut: String?
    public let heureFin: String?
    public let journeeEntiere: Bool
    public let lieu: String?
    public let statut: String
    public let nature: String
    public let role: String?
    public let reponse: String?
    public let eleveId: String?

    enum CodingKeys: String, CodingKey {
        case source, identifiant = "id", titre, jour, jourFin, heureDebut, heureFin, journeeEntiere, lieu, statut, nature, role, reponse, eleveId
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        source = try c.decode(String.self, forKey: .source)
        identifiant = try c.decodeIfPresent(String.self, forKey: .identifiant)
        titre = try c.decode(String.self, forKey: .titre)
        jour = try c.decode(String.self, forKey: .jour)
        jourFin = try c.decodeIfPresent(String.self, forKey: .jourFin)
        heureDebut = try c.decodeIfPresent(String.self, forKey: .heureDebut)
        heureFin = try c.decodeIfPresent(String.self, forKey: .heureFin)
        journeeEntiere = try c.decodeIfPresent(Bool.self, forKey: .journeeEntiere) ?? false
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? ""
        role = try c.decodeIfPresent(String.self, forKey: .role)
        reponse = try c.decodeIfPresent(String.self, forKey: .reponse)
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
    }

    public init(source: String, identifiant: String? = nil, titre: String, jour: String, jourFin: String? = nil, heureDebut: String? = nil,
                heureFin: String? = nil, journeeEntiere: Bool = false, lieu: String? = nil, statut: String = "publie", nature: String = "",
                role: String? = nil, reponse: String? = nil, eleveId: String? = nil) {
        self.source = source; self.identifiant = identifiant; self.titre = titre; self.jour = jour; self.jourFin = jourFin
        self.heureDebut = heureDebut; self.heureFin = heureFin; self.journeeEntiere = journeeEntiere; self.lieu = lieu; self.statut = statut
        self.nature = nature; self.role = role; self.reponse = reponse; self.eleveId = eleveId
    }
}

public struct SourceIndisponible: Decodable, Equatable, Sendable {
    public let source: String
    public let raison: String?
}

/// `GET /agenda?du=&au=` : plage de 42 jours au plus.
public struct VueAgenda: Decodable, Equatable, Sendable {
    public let du: String
    public let au: String
    public let elements: [ElementAgenda]
    public let sourcesIndisponibles: [SourceIndisponible]

    enum CodingKeys: String, CodingKey { case du, au, elements, sourcesIndisponibles }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        du = try c.decode(String.self, forKey: .du)
        au = try c.decode(String.self, forKey: .au)
        elements = try c.decodeIfPresent([ElementAgenda].self, forKey: .elements) ?? []
        sourcesIndisponibles = try c.decodeIfPresent([SourceIndisponible].self, forKey: .sourcesIndisponibles) ?? []
    }
}

public struct CouponAgenda: Decodable, Equatable, Sendable {
    public let question: String
    public let choix: [String]
    public let monChoix: Int?
}

/// `GET /agenda/evenements/{id}`. La liste des participants n'est jamais lue : l'appli n'en a pas besoin.
public struct EvenementAgenda: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let description: String?
    public let jour: String
    public let jourFin: String?
    public let heureDebut: String?
    public let heureFin: String?
    public let journeeEntiere: Bool
    public let lieu: String?
    public let statut: String
    public let motifAnnulation: String?
    public let organisateurNom: String?
    public let jeSuisOrganisateur: Bool
    public let maReponse: String?
    public let nbOui: Int
    public let nbNon: Int
    public let nbPeutEtre: Int
    public let nbEnAttente: Int
    public let coupon: CouponAgenda?

    enum CodingKeys: String, CodingKey {
        case id, titre, description, jour, jourFin, heureDebut, heureFin, journeeEntiere, lieu, statut, motifAnnulation, organisateurNom
        case jeSuisOrganisateur, maReponse, nbOui, nbNon, nbPeutEtre, nbEnAttente, coupon
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        titre = try c.decode(String.self, forKey: .titre)
        description = try c.decodeIfPresent(String.self, forKey: .description)
        jour = try c.decode(String.self, forKey: .jour)
        jourFin = try c.decodeIfPresent(String.self, forKey: .jourFin)
        heureDebut = try c.decodeIfPresent(String.self, forKey: .heureDebut)
        heureFin = try c.decodeIfPresent(String.self, forKey: .heureFin)
        journeeEntiere = try c.decodeIfPresent(Bool.self, forKey: .journeeEntiere) ?? false
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        motifAnnulation = try c.decodeIfPresent(String.self, forKey: .motifAnnulation)
        organisateurNom = try c.decodeIfPresent(String.self, forKey: .organisateurNom)
        jeSuisOrganisateur = try c.decodeIfPresent(Bool.self, forKey: .jeSuisOrganisateur) ?? false
        maReponse = try c.decodeIfPresent(String.self, forKey: .maReponse)
        nbOui = try c.decodeIfPresent(Int.self, forKey: .nbOui) ?? 0
        nbNon = try c.decodeIfPresent(Int.self, forKey: .nbNon) ?? 0
        nbPeutEtre = try c.decodeIfPresent(Int.self, forKey: .nbPeutEtre) ?? 0
        nbEnAttente = try c.decodeIfPresent(Int.self, forKey: .nbEnAttente) ?? 0
        coupon = try c.decodeIfPresent(CouponAgenda.self, forKey: .coupon)
    }
}

/// Réponses possibles à une invitation, dans l'ordre d'affichage.
public enum ReponseAgenda: String, CaseIterable, Identifiable, Sendable {
    case oui, peutEtre = "peut_etre", non
    public var id: String { rawValue }
    public var code: String { rawValue }
    public var libelle: String {
        switch self {
        case .oui: return "Je viens"
        case .peutEtre: return "Peut-être"
        case .non: return "Je ne viens pas"
        }
    }
}

/// Fichier joint à un travail (`PieceCahierDto`) ; ouvert par un lien court émis après contrôle des droits.
public struct PieceTravail: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let mimeType: String
}

struct LienPieceCahier: Decodable { let url: String }

/// Travail du cahier de textes (`TravailDto`).
public struct TravailCahier: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let matiereLibelle: String
    public let auteur: String
    /// `a_faire`, `a_rendre`, `controle`.
    public let typeTravail: String
    public let titre: String
    public let consigne: String
    public let pourLe: String
    public let dureeEstimeeMin: Int?
    public let renduEnLigne: Bool
    public let pieces: [PieceTravail]
    /// Présent quand des exercices en ligne sont joints : identifiant à passer à la passation.
    public let exercicesTravailId: String?

    enum CodingKeys: String, CodingKey { case id, matiereLibelle, auteur, typeTravail, titre, consigne, pourLe, dureeEstimeeMin, renduEnLigne, pieces, exercicesTravailId }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        matiereLibelle = try c.decodeIfPresent(String.self, forKey: .matiereLibelle) ?? ""
        auteur = try c.decodeIfPresent(String.self, forKey: .auteur) ?? ""
        typeTravail = try c.decodeIfPresent(String.self, forKey: .typeTravail) ?? "a_faire"
        titre = try c.decodeIfPresent(String.self, forKey: .titre) ?? ""
        consigne = try c.decodeIfPresent(String.self, forKey: .consigne) ?? ""
        pourLe = try c.decode(String.self, forKey: .pourLe)
        dureeEstimeeMin = try c.decodeIfPresent(Int.self, forKey: .dureeEstimeeMin)
        renduEnLigne = try c.decodeIfPresent(Bool.self, forKey: .renduEnLigne) ?? false
        pieces = try c.decodeIfPresent([PieceTravail].self, forKey: .pieces) ?? []
        exercicesTravailId = try c.decodeIfPresent(String.self, forKey: .exercicesTravailId)
    }
}

public struct RemiseCahier: Decodable, Equatable, Sendable {
    /// `rendu`, `corrige`.
    public let statut: String
    public let enRetard: Bool

    enum CodingKeys: String, CodingKey { case statut, enRetard }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
    }
}

/// `GET /cahier/agenda?du=&au=[&eleve_id=]` : un travail et l'état de l'élève (CDT-08).
public struct TravailAFaire: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { travail.id }
    public let travail: TravailCahier
    public let fait: Bool
    public let vu: Bool
    public let remise: RemiseCahier?

    enum CodingKeys: String, CodingKey { case travail, fait, vu, remise }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        travail = try c.decode(TravailCahier.self, forKey: .travail)
        fait = try c.decodeIfPresent(Bool.self, forKey: .fait) ?? false
        vu = try c.decodeIfPresent(Bool.self, forKey: .vu) ?? false
        remise = try c.decodeIfPresent(RemiseCahier.self, forKey: .remise)
    }
}

/// `GET /eleves/{id}/edt/changements?du=&au=` : aucun motif libre, seulement un motif public éventuel.
public struct ChangementEdt: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { creneauId + jour + nature }
    public let creneauId: String
    public let jour: String
    /// `annulation`, `remplacement`, `changement_salle`, `deplacement`.
    public let nature: String
    public let matiereLibelle: String
    public let classe: String
    public let heureDebut: String
    public let heureFin: String
    public let nouvelleSalle: String?
    public let remplacantNom: String?
    public let nouveauJour: String?
    public let nouvelleHeureDebut: String?
    public let nouvelleHeureFin: String?
    public let motifPublic: String?
}

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour les droits et la minimisation.
public extension Module {
    static let calendrier = Module(id: "calendrier", titre: "Agenda", ordre: 85, symbole: "calendar.badge.clock")
}

public enum AgendaMobile {
    /// Agenda (socle 19) : événements, rendez-vous et échéances de la personne, ou de l'enfant pour une famille. Tous les profils.
    public static let declaration = DeclarationModule(.calendrier, priorite: 7) { _ in true }

    /// Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixesChemins = ["/agenda", "/cahier/agenda", "/cahier/travaux/"]

    /// Durée de la plage affichée (le serveur refuse 42 jours ou plus).
    public static let joursAffiches = 14

    /// Sources demandées : `echeances`, `partages` et `sorties` ne sont pas encore branchées côté serveur (message permanent sinon).
    public static let sources = "evenements,rendez_vous,edt,calendrier,semaine_etablissement"

    static let calendrier: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "UTC")!
        return c
    }()

    static func composantes(_ iso: String) -> (Int, Int, Int)? {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]) else { return nil }
        return (a, m, j)
    }

    static func date(_ iso: String) -> Date? {
        guard let (a, m, j) = composantes(iso) else { return nil }
        let d = calendrier.date(from: DateComponents(year: a, month: m, day: j))
        // Une date impossible (31/02) est ramenée par le calendrier : on la refuse.
        guard let d, calendrier.component(.day, from: d) == j, calendrier.component(.month, from: d) == m else { return nil }
        return d
    }

    static func iso(_ d: Date) -> String {
        let c = calendrier.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    /// `[du, au]` : `jours` jours à partir du jour `depuis` (`AAAA-MM-JJ`) ; `nil` si le jour est illisible.
    public static func plage(depuis: String, jours: Int = joursAffiches) -> (du: String, au: String)? {
        guard let d = date(depuis), let fin = calendrier.date(byAdding: .day, value: min(max(jours - 1, 0), 40), to: d) else { return nil }
        return (iso(d), iso(fin))
    }

    public static func hhmm(_ h: String?) -> String? {
        guard let h, h.count >= 5 else { return nil }
        return String(h.prefix(5))
    }

    /// Éléments classés par jour puis par heure (une journée entière avant les heures), jours croissants.
    public static func parJour(_ v: VueAgenda) -> [(jour: String, elements: [ElementAgenda])] {
        Dictionary(grouping: v.elements, by: \.jour).keys.sorted().map { j in
            let l = v.elements.filter { $0.jour == j }.sorted { a, b in
                if a.journeeEntiere != b.journeeEntiere { return a.journeeEntiere }
                let (ha, hb) = (a.heureDebut ?? "", b.heureDebut ?? "")
                if ha != hb { return ha < hb }
                return a.titre < b.titre
            }
            return (j, l)
        }
    }

    public static func horaire(_ e: ElementAgenda) -> String {
        horaire(entiere: e.journeeEntiere, jour: e.jour, jourFin: e.jourFin, debut: e.heureDebut, fin: e.heureFin)
    }

    public static func horaire(entiere: Bool, jour: String, jourFin: String?, debut: String?, fin: String?) -> String {
        let plusieursJours = jourFin.map { $0 > jour } ?? false
        if entiere && plusieursJours, let f = jourFin { return "Du \(dateCourte(jour)) au \(dateCourte(f))" }
        if entiere { return "Toute la journée" }
        if let d = hhmm(debut), let f = hhmm(fin) { return "\(d)–\(f)" }
        if let d = hhmm(debut) { return "à \(d)" }
        return ""
    }

    private static let mois = ["", "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."]
    private static let semaine = ["", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    /// `2026-12-07` → `07/12`.
    public static func dateCourte(_ iso: String) -> String {
        guard let (_, m, j) = composantes(iso) else { return iso }
        return String(format: "%02d/%02d", j, m)
    }

    /// `2026-12-07` → `lundi 7 déc.` ; une date illisible est rendue telle quelle.
    public static func titreJour(_ iso: String) -> String {
        guard let d = date(iso), let (_, m, j) = composantes(iso) else { return iso }
        let iso8601 = (calendrier.component(.weekday, from: d) + 5) % 7 + 1
        return "\(semaine[iso8601]) \(j) \(mois[m])"
    }

    public static func libelleNature(_ source: String) -> String {
        switch source {
        case "rendez_vous": return "Rendez-vous"
        case "edt": return "Cours"
        case "calendrier": return "Calendrier de l'établissement"
        case "sorties": return "Sortie"
        case "echeances": return "Échéance"
        case "semaine_etablissement": return "Semaine de l'établissement"
        case "partages": return "Agenda partagé"
        default: return "Événement"
        }
    }

    public static func libelleReponse(_ code: String?) -> String? {
        switch code {
        case "oui": return "Vous venez"
        case "non": return "Vous ne venez pas"
        case "peut_etre": return "Peut-être"
        case "en_attente": return "Réponse attendue"
        default: return nil
        }
    }

    /// Détail de ligne : horaire, lieu, statut (annulé) et réponse du lecteur.
    public static func detailLigne(_ e: ElementAgenda) -> String {
        var l: [String] = []
        let h = horaire(e)
        if !h.isEmpty { l.append(h) }
        if let lieu = e.lieu, !lieu.isEmpty { l.append(lieu) }
        if e.statut == "annule" || e.statut == "annulee" { l.append("Annulé") }
        if let r = libelleReponse(e.reponse) { l.append(r) }
        return l.joined(separator: " · ")
    }

    /// Seuls les événements ont un détail et une invitation (`GET /agenda/evenements/{id}`).
    public static func ouvrable(_ e: ElementAgenda) -> Bool { e.source == "evenements" && !(e.identifiant ?? "").isEmpty }

    /// Réponse possible : publié, pas organisateur. Le serveur refuse tout autre cas (404 ou 409).
    public static func peutRepondre(_ e: EvenementAgenda) -> Bool { e.statut == "publie" && !e.jeSuisOrganisateur && e.maReponse != nil }

    public static func sourcesAbsentes(_ v: VueAgenda) -> String? {
        var vus: [String] = []
        for s in v.sourcesIndisponibles { let l = libelleNature(s.source); if !vus.contains(l) { vus.append(l) } }
        return vus.isEmpty ? nil : "Non disponible pour le moment : \(vus.joined(separator: ", "))."
    }

    public static func intentionReponse(_ id: String, _ r: ReponseAgenda) -> String { "agenda-reponse:\(id):\(r.code)" }
    public static func intentionCoupon(_ id: String, _ choix: Int) -> String { "agenda-coupon:\(id):\(choix)" }

    // MARK: Cahier : à faire

    public static func libelleType(_ t: String) -> String {
        switch t {
        case "a_rendre": return "À rendre"
        case "controle": return "Contrôle"
        default: return "À faire"
        }
    }

    public static func libelleDuree(_ min: Int?) -> String? {
        guard let m = min, m > 0 else { return nil }
        if m < 60 { return "\(m) min" }
        return "\(m / 60) h" + (m % 60 > 0 ? String(format: " %02d", m % 60) : "")
    }

    public static func libelleRemise(_ r: RemiseCahier?) -> String? {
        guard let r else { return nil }
        if r.statut == "corrige" { return "Corrigé" }
        return r.enRetard ? "Rendu en retard" : "Rendu"
    }

    /// Une ligne de travail : type, durée, auteur, état de la remise.
    public static func detailTravail(_ a: TravailAFaire) -> String {
        var l: [String] = []
        if a.travail.typeTravail != "a_faire" { l.append(libelleType(a.travail.typeTravail)) }
        if let d = libelleDuree(a.travail.dureeEstimeeMin) { l.append(d) }
        if !a.travail.auteur.isEmpty { l.append(a.travail.auteur) }
        if let r = libelleRemise(a.remise) { l.append(r) }
        return l.joined(separator: " · ")
    }

    /// Un travail à rendre en ligne se remet sur le web (dépôt de fichiers) : l'appli n'en fait que la lecture.
    public static func remiseSurLeWeb(_ a: TravailAFaire) -> Bool { a.travail.renduEnLigne && a.remise == nil }

    /// Travaux triés : non faits d'abord, puis par date.
    public static func trier(_ l: [TravailAFaire]) -> [TravailAFaire] {
        l.sorted { a, b in
            if a.fait != b.fait { return !a.fait }
            if a.travail.pourLe != b.travail.pourLe { return a.travail.pourLe < b.travail.pourLe }
            return a.travail.matiereLibelle < b.travail.matiereLibelle
        }
    }

    public static func intentionFait(_ id: String, _ fait: Bool) -> String { "cahier-fait:\(id):\(fait)" }

    // MARK: EDT : changements

    public static func libelleChangement(_ c: ChangementEdt) -> String {
        switch c.nature {
        case "annulation": return "Cours annulé"
        case "remplacement": return "Cours remplacé" + (c.remplacantNom.flatMap { $0.isEmpty ? nil : " par \($0)" } ?? "")
        case "changement_salle": return "Changement de salle" + (c.nouvelleSalle.flatMap { $0.isEmpty ? nil : " : \($0)" } ?? "")
        case "deplacement":
            guard let j = c.nouveauJour else { return "Cours déplacé" }
            return "Cours déplacé au \(titreJour(j))" + (hhmm(c.nouvelleHeureDebut).map { " à \($0)" } ?? "")
        default: return "Changement"
        }
    }

    public static func detailChangement(_ c: ChangementEdt) -> String {
        var l: [String] = []
        if let d = hhmm(c.heureDebut) { l.append("\(d)–\(hhmm(c.heureFin) ?? "")") }
        if !c.matiereLibelle.isEmpty { l.append(c.matiereLibelle) }
        if let m = c.motifPublic, !m.isEmpty { l.append(m) }
        return l.joined(separator: " · ")
    }

    /// Changements à venir (jour d'aujourd'hui compris), du plus proche au plus lointain.
    public static func changementsAVenir(_ l: [ChangementEdt], aujourdhui: String) -> [ChangementEdt] {
        l.filter { $0.jour >= aujourdhui }.sorted { ($0.jour, $0.heureDebut) < ($1.jour, $1.heureDebut) }
    }
}

public extension ApiClient {
    func agenda(du: String, au: String, eleveId: String? = nil) async throws -> VueAgenda {
        try await get("/agenda?du=\(q(du))&au=\(q(au))&sources=\(AgendaMobile.sources)" + (eleveId.map { "&eleve_id=\(q($0))" } ?? ""))
    }

    func evenementAgenda(_ id: String) async throws -> EvenementAgenda { try await get("/agenda/evenements/\(seg(id))") }

    func repondreInvitation(_ id: String, _ r: ReponseAgenda, cle: String? = nil) async throws -> EvenementAgenda {
        try decoder(try await envoyer("POST", "/agenda/evenements/\(seg(id))/reponse", corps: try Self.encodeur.encode(["reponse": r.code]), cle: cle))
    }

    func repondreCoupon(_ id: String, choix: Int, cle: String? = nil) async throws -> EvenementAgenda {
        try decoder(try await envoyer("POST", "/agenda/evenements/\(seg(id))/coupon", corps: try Self.encodeur.encode(["choix": choix]), cle: cle))
    }

    func travauxAFaire(du: String, au: String, eleveId: String? = nil) async throws -> [TravailAFaire] {
        try await get("/cahier/agenda?du=\(q(du))&au=\(q(au))" + (eleveId.map { "&eleve_id=\(q($0))" } ?? ""))
    }

    /// L'élève marque son travail fait ou non (la famille lit seulement : le serveur refuse son compte).
    func marquerTravailFait(_ id: String, fait: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("PUT", "/cahier/travaux/\(seg(id))/fait", corps: try Self.encodeur.encode(["fait": fait]), cle: cle)
    }

    func changementsEdt(eleveId: String, du: String, au: String) async throws -> [ChangementEdt] {
        try await get("/eleves/\(seg(eleveId))/edt/changements?du=\(q(du))&au=\(q(au))")
    }
}

public extension ApiClient {
    /// Octets d'un fichier joint à un travail : lien court (`POST /cahier/pieces/{id}/lien`) puis lecture en mémoire.
    func octetsPieceTravail(_ pieceId: String) async throws -> Data {
        let lien: LienPieceCahier = try decoder(try await envoyer("POST", "/cahier/pieces/\(seg(pieceId))/lien", corps: nil))
        return try await octetsSignes(lien.url)
    }
}
