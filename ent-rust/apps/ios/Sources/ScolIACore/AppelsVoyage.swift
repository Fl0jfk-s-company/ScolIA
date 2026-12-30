import Foundation

// MARK: Voyages : fiche d'appel et appels d'étape hors ligne (socle 42, VOY-203, CV-39, CV-41)
// Miroir de `AppelsVoyage.kt`. Sources : `ent-db/src/voyages_appels_repo.rs` (`GET /voyages/{id}/appel/fiche`, porteur et
// encadrants de la sortie seulement) et `voyages_appel_etape.rs` (`POST /voyages/{id}/appels-etape`, 50 appels au plus). La
// fiche est gardée chiffrée sur le téléphone (fin de la sortie + 1 jour, 14 jours au plus) ; l'appel est noté avec sa clé
// d'appareil (`cle_client`) et l'heure du geste (`fait_le`), puis part au retour du réseau sans être compté deux fois. Le serveur
// juge chaque appel seul. Aucune donnée de santé dans la fiche.

public struct EtapeFiche: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let ordre: Int
    public let type: String
    public let debut: String
    public let fin: String?
    public let lieu: String?
    public let appelRequis: Bool
    public init(id: String, ordre: Int = 0, type: String = "", debut: String = "", fin: String? = nil, lieu: String? = nil, appelRequis: Bool = false) {
        self.id = id; self.ordre = ordre; self.type = type; self.debut = debut; self.fin = fin; self.lieu = lieu; self.appelRequis = appelRequis
    }
}

public struct ContactFiche: Codable, Equatable, Sendable {
    public let nom: String
    public let prenom: String?
    public let relation: String
    public let telephone: String?
    public let telephone2: String?
    public init(nom: String, prenom: String? = nil, relation: String = "", telephone: String? = nil, telephone2: String? = nil) {
        self.nom = nom; self.prenom = prenom; self.relation = relation; self.telephone = telephone; self.telephone2 = telephone2
    }
}

public struct ParticipantFiche: Codable, Equatable, Sendable, Identifiable {
    public let participantId: String
    public let nom: String
    public let prenom: String
    public let contacts: [ContactFiche]
    public var id: String { participantId }
    public init(participantId: String, nom: String, prenom: String, contacts: [ContactFiche] = []) {
        self.participantId = participantId; self.nom = nom; self.prenom = prenom; self.contacts = contacts
    }
}

public struct AdulteFiche: Codable, Equatable, Sendable {
    public let nom: String
    public let prenom: String?
    public let role: String
    public let telephone: String?
    public init(nom: String, prenom: String? = nil, role: String = "", telephone: String? = nil) {
        self.nom = nom; self.prenom = prenom; self.role = role; self.telephone = telephone
    }
}

public struct FicheAppelVoyage: Codable, Equatable, Sendable {
    public let sortieId: String
    public let titre: String
    public let etat: String
    public let debut: String
    public let fin: String
    public let pointRendezVous: String?
    public let consignesTransport: String?
    public let etapes: [EtapeFiche]
    public let participants: [ParticipantFiche]
    public let adultes: [AdulteFiche]
    public let genereeLe: String
    public init(sortieId: String, titre: String, etat: String = "", debut: String = "", fin: String = "", pointRendezVous: String? = nil,
                consignesTransport: String? = nil, etapes: [EtapeFiche] = [], participants: [ParticipantFiche] = [],
                adultes: [AdulteFiche] = [], genereeLe: String = "") {
        self.sortieId = sortieId; self.titre = titre; self.etat = etat; self.debut = debut; self.fin = fin
        self.pointRendezVous = pointRendezVous; self.consignesTransport = consignesTransport; self.etapes = etapes
        self.participants = participants; self.adultes = adultes; self.genereeLe = genereeLe
    }
}

public struct AppelEtapeSaisie: Codable, Equatable, Sendable {
    public let cleClient: String
    public let etapeId: String
    public let faitLe: String
    public let presents: [String]
    public init(cleClient: String, etapeId: String, faitLe: String, presents: [String]) {
        self.cleClient = cleClient; self.etapeId = etapeId; self.faitLe = faitLe; self.presents = presents
    }
}

public struct ResultatAppelEtape: Codable, Equatable, Sendable {
    public let cleClient: String
    public let accepte: Bool
    public let deja: Bool?
    public let erreur: String?
    public let attendus: Int?
    public let presents: Int?
    public let absents: Int?
    public let absentsIds: [String]?
    public let differe: Bool?
    public init(cleClient: String, accepte: Bool, deja: Bool? = false, erreur: String? = nil, attendus: Int? = 0, presents: Int? = 0,
                absents: Int? = 0, absentsIds: [String]? = [], differe: Bool? = false) {
        self.cleClient = cleClient; self.accepte = accepte; self.deja = deja; self.erreur = erreur; self.attendus = attendus
        self.presents = presents; self.absents = absents; self.absentsIds = absentsIds; self.differe = differe
    }
}

/// Bilan d'un envoi, dit à l'écran. `absentsIds` : à retrouver tout de suite (CV-39).
public struct BilanAppelsEtape: Equatable, Sendable {
    public let envoyes: Int
    public let differes: Int
    public let refuses: [String]
    public let absentsIds: [String]
    public init(envoyes: Int, differes: Int, refuses: [String], absentsIds: [String]) {
        self.envoyes = envoyes; self.differes = differes; self.refuses = refuses; self.absentsIds = absentsIds
    }
}

/// Un appel gardé sur le téléphone. `refus` : le serveur l'a refusé ; il reste là jusqu'à être refait ou abandonné.
public struct AppelGarde: Codable, Equatable, Sendable {
    public let saisie: AppelEtapeSaisie
    public let refus: String?
    public init(saisie: AppelEtapeSaisie, refus: String? = nil) { self.saisie = saisie; self.refus = refus }
}

/// Journal local des appels d'étape non envoyés ou refusés. Logique pure (testée hors iOS) ; la persistance chiffrée est celle
/// de l'application (`exporter` / `importer`), effacée à la fin de la session.
public struct JournalAppelsVoyage: Sendable {
    private var appels: [String: [AppelGarde]] = [:]
    private var ordre: [String] = []
    private let identifiant: @Sendable () -> String
    private let maintenant: @Sendable () -> String

    public init(identifiant: @escaping @Sendable () -> String = { UUID().uuidString.lowercased() },
                maintenant: @escaping @Sendable () -> String = { ISO8601DateFormatter().string(from: Date()) }) {
        self.identifiant = identifiant; self.maintenant = maintenant
    }

    /// Note un appel : « enregistré sur le téléphone, non envoyé ». Les présents sont dédoublonnés.
    @discardableResult
    public mutating func noter(sortieId: String, etapeId: String, presents: [String]) -> AppelEtapeSaisie {
        var vus = Set<String>()
        let uniques = presents.filter { vus.insert($0).inserted }
        let a = AppelEtapeSaisie(cleClient: identifiant(), etapeId: etapeId, faitLe: maintenant(), presents: uniques)
        if appels[sortieId] == nil { appels[sortieId] = []; ordre.append(sortieId) }
        appels[sortieId]?.append(AppelGarde(saisie: a))
        return a
    }

    /// Appels à envoyer (les refusés n'y sont pas).
    public func enAttente(_ sortieId: String) -> [AppelEtapeSaisie] { (appels[sortieId] ?? []).filter { $0.refus == nil }.map(\.saisie) }
    public func refuses(_ sortieId: String) -> [AppelGarde] { (appels[sortieId] ?? []).filter { $0.refus != nil } }
    public func nbEnAttente() -> Int { ordre.reduce(0) { $0 + enAttente($1).count } }
    /// Sorties qui ont quelque chose à envoyer ou à reprendre, même terminées.
    public func sorties() -> [String] { ordre }
    public func estVide() -> Bool { appels.isEmpty }

    /// Prochain lot à envoyer (50 au plus, dans l'ordre de saisie) ; `nil` s'il n'y a rien.
    public func lot(_ sortieId: String) -> [AppelEtapeSaisie]? {
        let l = Array(enAttente(sortieId).prefix(AppelsVoyage.lotMax))
        return l.isEmpty ? nil : l
    }

    /// Les appels acceptés quittent le téléphone ; les refusés y restent, avec la raison.
    public mutating func appliquerReponse(sortieId: String, _ resultats: [ResultatAppelEtape]) -> BilanAppelsEtape {
        let recus = Dictionary(resultats.map { ($0.cleClient, $0) }, uniquingKeysWith: { a, _ in a })
        if let liste = appels[sortieId] {
            garder(sortieId, liste.compactMap { g in
                guard let r = recus[g.saisie.cleClient] else { return g }
                return r.accepte ? nil : AppelGarde(saisie: g.saisie, refus: AppelsVoyage.libelleErreur(r.erreur))
            })
        }
        let acceptes = resultats.filter(\.accepte)
        var vus = Set<String>()
        let absents = acceptes.flatMap { $0.absentsIds ?? [] }.filter { vus.insert($0).inserted }
        return BilanAppelsEtape(
            envoyes: acceptes.count,
            differes: acceptes.filter { $0.differe ?? false }.count,
            refuses: resultats.filter { !$0.accepte }.map { AppelsVoyage.libelleErreur($0.erreur) },
            absentsIds: absents)
    }

    /// Refait un appel refusé avec la liste à jour : les présents qui ne sont plus attendus en sortent ; l'heure du geste reste.
    public mutating func refaire(sortieId: String, cleClient: String, attendus: [String]) {
        guard var liste = appels[sortieId],
              let i = liste.firstIndex(where: { $0.saisie.cleClient == cleClient && $0.refus != nil }) else { return }
        let s = liste[i].saisie
        let ici = Set(attendus)
        liste[i] = AppelGarde(saisie: AppelEtapeSaisie(cleClient: s.cleClient, etapeId: s.etapeId, faitLe: s.faitLe,
                                                       presents: s.presents.filter { ici.contains($0) }))
        appels[sortieId] = liste
    }

    public mutating func abandonner(sortieId: String, cleClient: String) {
        garder(sortieId, (appels[sortieId] ?? []).filter { $0.saisie.cleClient != cleClient })
    }

    private mutating func garder(_ sortieId: String, _ liste: [AppelGarde]) {
        if liste.isEmpty { appels[sortieId] = nil; ordre.removeAll { $0 == sortieId } } else { appels[sortieId] = liste }
    }

    public mutating func toutEffacer() { appels = [:]; ordre = [] }

    public func exporter() throws -> Data {
        try JSONEncoder().encode(ordre.map { Entree(sortie: $0, appels: appels[$0] ?? []) })
    }

    public mutating func importer(_ data: Data) throws {
        let l = try JSONDecoder().decode([Entree].self, from: data)
        appels = [:]; ordre = []
        for e in l where !e.appels.isEmpty { appels[e.sortie] = e.appels; ordre.append(e.sortie) }
    }

    private struct Entree: Codable { let sortie: String; let appels: [AppelGarde] }
}

extension BilanAppelsEtape {
    public func plus(_ o: BilanAppelsEtape) -> BilanAppelsEtape {
        var vus = Set<String>()
        return BilanAppelsEtape(envoyes: envoyes + o.envoyes, differes: differes + o.differes, refuses: refuses + o.refuses,
                                absentsIds: (absentsIds + o.absentsIds).filter { vus.insert($0).inserted })
    }
}

/// Ce qu'un envoi de tout le journal a donné. `erreur` : la première erreur du serveur ; ce qui n'est pas parti reste gardé.
public struct EnvoiAppels {
    public var bilans: [String: BilanAppelsEtape] = [:]
    public var coupure = false
    public var erreur: Error?
    public init() {}
}

/// Envoie les appels en attente de toutes les sorties (même terminées). Rien ne se perd sur erreur : une coupure ou une session
/// finie arrête tout ; toute autre erreur laisse cette sortie de côté et passe à la suivante.
@MainActor
public func envoyerAppelsEnAttente(
    journal: () -> JournalAppelsVoyage,
    appliquer: (String, [ResultatAppelEtape]) -> BilanAppelsEtape,
    envoyer: (String, [AppelEtapeSaisie]) async throws -> [ResultatAppelEtape]
) async -> EnvoiAppels {
    var e = EnvoiAppels()
    for sortie in journal().sorties() {
        while let lot = journal().lot(sortie) {
            do {
                let r = try await envoyer(sortie, lot)
                let b = appliquer(sortie, r)
                e.bilans[sortie] = e.bilans[sortie]?.plus(b) ?? b
                // Aucun résultat pour ce lot : on n'insiste pas (pas de boucle).
                if !r.contains(where: { x in lot.contains { $0.cleClient == x.cleClient } }) { break }
            } catch ErreurApi.horsLigne {
                e.coupure = true
                return e
            } catch ErreurApi.nonAuthentifie {
                e.erreur = ErreurApi.nonAuthentifie
                return e
            } catch ErreurApi.appliTropAncienne(let m) {
                e.erreur = ErreurApi.appliTropAncienne(m)
                return e
            } catch {
                if e.erreur == nil { e.erreur = error }
                break
            }
        }
    }
    return e
}

/// Index des fiches gardées sur le téléphone (identifiant, titre).
struct IndexFiche: Codable, Equatable { let id: String; let titre: String }

public enum AppelsVoyage {
    public static let lotMax = 50
    private static let jour: TimeInterval = 24 * 3600

    public static let messageCoupure = "Pas de réseau : l'appel reste sur le téléphone et repartira à la prochaine ouverture de l'appli avec le réseau, sans être compté deux fois."
    public static let cleJournal = "voyage.appels_etape.journal"
    public static let cleIndex = "voyage.fiche_appel.index"

    public static func cleFiche(_ sortieId: String) -> String { "voyage.fiche_appel.\(sortieId)" }

    public static func encoderIndex(_ l: [(id: String, titre: String)]) -> Data {
        (try? JSONEncoder().encode(l.map { IndexFiche(id: $0.id, titre: $0.titre) })) ?? Data()
    }

    public static func decoderIndex(_ d: Data) -> [(id: String, titre: String)] {
        ((try? JSONDecoder().decode([IndexFiche].self, from: d)) ?? []).map { (id: $0.id, titre: $0.titre) }
    }

    /// Sorties où l'on peut préparer et faire l'appel : prête ou en cours, et détail permis (porteur ou encadrant).
    public static func appelPossible(_ v: VoyageResume) -> Bool { v.accesDetail && (v.etat == "prete" || v.etat == "en_cours") }

    /// La fiche reste jusqu'au lendemain de la fin de la sortie, 14 jours au plus (`EntreeCache` borne déjà à 14 jours).
    public static func entreeFiche(_ f: FicheAppelVoyage, brut: Data, maintenant: Date) -> EntreeCache {
        let fin = ISO8601DateFormatter().date(from: f.fin) ?? maintenant
        return EntreeCache(json: brut, horodatage: maintenant, expire: Swift.max(fin, maintenant).addingTimeInterval(jour),
                           plafond: DureeCache.plafondVoyage)
    }

    public static func attendus(_ f: FicheAppelVoyage) -> [String] { f.participants.map(\.participantId) }

    /// Étapes à appeler d'abord, puis les autres.
    public static func etapesTriees(_ f: FicheAppelVoyage) -> [EtapeFiche] {
        f.etapes.sorted { a, b in a.appelRequis != b.appelRequis ? a.appelRequis : a.ordre < b.ordre }
    }

    /// Les absents, à retrouver tout de suite : noms pris sur la fiche (téléphone), jamais renvoyés par le serveur.
    public static func absents(_ f: FicheAppelVoyage, presents: [String]) -> [ParticipantFiche] {
        let ici = Set(presents)
        return f.participants.filter { !ici.contains($0.participantId) }
    }

    public static func libelleBilan(_ b: BilanAppelsEtape) -> String {
        let base: String
        switch b.envoyes {
        case 0: base = "Aucun appel envoyé"
        case 1: base = "1 appel envoyé"
        default: base = "\(b.envoyes) appels envoyés"
        }
        var suite: [String] = []
        if b.differes > 0 { suite.append("\(b.differes) saisi\(b.differes > 1 ? "s" : "") hors ligne, avec l'heure du geste") }
        if !b.refuses.isEmpty {
            var vus = Set<String>()
            suite.append("refusé : " + b.refuses.filter { vus.insert($0).inserted }.joined(separator: " ; "))
        }
        return suite.isEmpty ? base + "." : base + " (" + suite.joined(separator: ", ") + ")."
    }

    public static func libelleErreur(_ code: String?) -> String {
        switch code {
        case "heure_future": return "l'heure du téléphone est en avance : corrigez-la"
        case "avant_la_sortie": return "geste antérieur au début de la sortie"
        case "apres_le_retour": return "geste postérieur au retour"
        case "etape_inconnue": return "étape inconnue"
        case "participant_inconnu": return "participant étranger à la sortie"
        default: return "appel refusé"
        }
    }

    public static func libelleEnAttente(_ n: Int) -> String {
        switch n {
        case 0: return "Rien en attente."
        case 1: return "1 appel enregistré sur le téléphone, non envoyé."
        default: return "\(n) appels enregistrés sur le téléphone, non envoyés."
        }
    }

    /// Absents : confirmation avant d'enregistrer, car l'écart déclenche la recherche de l'élève.
    public static func confirmation(nbAbsents: Int) -> String? {
        nbAbsents == 0 ? nil : "\(nbAbsents) \(nbAbsents > 1 ? "élèves non comptés présents" : "élève non compté présent") : enregistrer l'appel ?"
    }
}

/// Événement de terrain déclaré par l'encadrant (VOY-186) : la direction le reçoit et décide de l'avis aux familles.
public struct SaisieTerrain: Encodable, Equatable, Sendable {
    public let type: String
    public let texte: String
    public let nouvelleHeureRetour: String?
    public let proposerAvis: Bool
}

public enum TerrainVoyage {
    public static let types: [(code: String, libelle: String)] = [
        ("point_situation", "Point de situation"),
        ("retard_retour", "Retard au retour"),
        ("incident_transport", "Incident de transport"),
        ("incident_grave", "Incident grave"),
    ]

    /// `nil` tant que la saisie est incomplète (texte, ou heure « 19:30 » pour un retard).
    public static func saisie(type: String, texte: String, heure: String, jour: Date) -> SaisieTerrain? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return nil }
        var retour: String?
        if type == "retard_retour" {
            let parts = heure.replacingOccurrences(of: "h", with: ":").split(separator: ":").compactMap { Int($0) }
            var cal = Calendar(identifier: .gregorian)
            cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
            guard parts.count == 2, (0..<24).contains(parts[0]), (0..<60).contains(parts[1]),
                  let d = cal.date(bySettingHour: parts[0], minute: parts[1], second: 0, of: jour) else { return nil }
            retour = ISO8601DateFormatter().string(from: d)
        }
        return SaisieTerrain(type: type, texte: t, nouvelleHeureRetour: retour, proposerAvis: type == "retard_retour" || type == "incident_transport")
    }
}

public extension ApiClient {
    func declarerTerrain(_ sortieId: String, _ saisie: SaisieTerrain, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/voyages/\(seg(sortieId))/terrain", corps: try Self.encodeur.encode(saisie), cle: cle)
    }

    /// La fiche décodée et son JSON brut (gardé tel quel, chiffré, sur le téléphone).
    func ficheAppelVoyage(_ sortieId: String) async throws -> (FicheAppelVoyage, Data) {
        let brut = try await getBrut("/voyages/\(seg(sortieId))/appel/fiche")
        return (try decoder(brut), brut)
    }

    /// Envoie un lot, avec une clé d'idempotence neuve : un lot change d'un essai à l'autre ; `cle_client` empêche tout doublon.
    func envoyerAppelsEtape(_ sortieId: String, _ lot: [AppelEtapeSaisie]) async throws -> [ResultatAppelEtape] {
        try decoder(try await envoyer("POST", "/voyages/\(seg(sortieId))/appels-etape", corps: try Self.encodeur.encode(lot), cle: nil))
    }
}
