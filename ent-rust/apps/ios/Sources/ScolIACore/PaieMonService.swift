import Foundation

// « Mon service » (socle 49, lots RH3a, RH23 et RH24, écran RH-M1) : mes compteurs (congés, heures), mes engagements et qui me
// paie, mon état de service du mois avec la contestation d'une ligne. Miroir de `PaieMonService.kt`. Le serveur décide de tout
// (`ent-api/src/paie_rh.rs`, `paie_rh23.rs`, `paie_rh24.rs`) : le salarié est retrouvé par sa session, il ne voit que ses
// propres données. Jamais de montant, aucune donnée médicale. Jamais mis en cache hors ligne. Fichier à part (extensions).

// MARK: - Modèles (décodés avec `.convertFromSnakeCase`)

public struct MonSolde: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let unite: String
    public let soldeMilli: Int64
    public init(code: String, libelle: String, unite: String, soldeMilli: Int64) {
        self.code = code; self.libelle = libelle; self.unite = unite; self.soldeMilli = soldeMilli
    }
}

public struct MonEngagement: Decodable, Equatable, Sendable {
    public let natureEngagement: String
    public let du: String
    public let au: String?
    public let regimeJuridique: String?
    public let payeurType: String?
    public let traitement: String?
    public let confirme: Bool
    public init(natureEngagement: String, du: String, au: String? = nil, regimeJuridique: String? = nil,
                payeurType: String? = nil, traitement: String? = nil, confirme: Bool = false) {
        self.natureEngagement = natureEngagement; self.du = du; self.au = au; self.regimeJuridique = regimeJuridique
        self.payeurType = payeurType; self.traitement = traitement; self.confirme = confirme
    }
}

public struct LigneEtatService: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let engagementId: String
    public let natureCode: String
    public let du: String
    public let au: String
    public let heuresCentiemes: Int64?
    public let quantite: Int64?
    public let origine: String
    public init(id: String, engagementId: String, natureCode: String, du: String, au: String,
                heuresCentiemes: Int64? = nil, quantite: Int64? = nil, origine: String) {
        self.id = id; self.engagementId = engagementId; self.natureCode = natureCode; self.du = du; self.au = au
        self.heuresCentiemes = heuresCentiemes; self.quantite = quantite; self.origine = origine
    }
}

public struct MonEtatService: Decodable, Equatable, Identifiable, Sendable {
    public let etatId: String
    public let mois: String
    public let etat: String
    public let lignes: [LigneEtatService]
    public var id: String { etatId }
    public init(etatId: String, mois: String, etat: String, lignes: [LigneEtatService] = []) {
        self.etatId = etatId; self.mois = mois; self.etat = etat; self.lignes = lignes
    }
}

public struct MaContestationEtat: Decodable, Equatable, Sendable {
    public let id: String
    public let etatId: String
    public let ligneId: String?
    public let objet: String
    public let traitee: Bool
    public let reponse: String?
}

// MARK: - Appels

public enum CheminsPaieMonService {
    public static let compteurs = "/rh/compteurs/moi"
    public static let engagements = "/rh/moi/engagements"
    public static func etatService(_ mois: String) -> String { "/rh/moi/etat-service?mois=\(seg(mois))" }
    public static func contestation(_ etat: String) -> String { "/rh/etats/\(seg(etat))/contestations" }
}

public extension ApiClient {
    /// Mes compteurs (congés payés, heures annualisées…), soldes en millièmes.
    func paieMesCompteurs() async throws -> [MonSolde] { try await get(CheminsPaieMonService.compteurs) }

    /// Mes engagements et qui me paie, sans aucun montant.
    func paieMesEngagements() async throws -> [MonEngagement] {
        do {
            return try await get(CheminsPaieMonService.engagements)
        } catch ErreurApi.introuvable {
            return [] // le serveur répond 404 quand le salarié n'a aucun engagement
        }
    }

    /// Mon état de service d'un mois (premier jour du mois, `AAAA-MM-01`), avant arrêté.
    func paieMonEtatService(_ mois: String) async throws -> [MonEtatService] {
        do {
            return try await get(CheminsPaieMonService.etatService(mois))
        } catch ErreurApi.introuvable {
            return [] // 404 du serveur = aucun état préparé ce mois-ci
        }
    }

    /// Je conteste une ligne de mon état de service. `cle` : même intention rejouée = même clé d'idempotence.
    func paieContesterEtat(_ etat: String, ligne: String?, objet: String, cle: String? = nil) async throws -> MaContestationEtat {
        var corps = ["objet": objet.trimmingCharacters(in: .whitespacesAndNewlines)]
        if let ligne { corps["ligne_id"] = ligne }
        return try await post(CheminsPaieMonService.contestation(etat), corps, cle: cle)
    }
}

// MARK: - Logique d'écran (mêmes textes que le web et Android)

public enum PaieMonService {
    public static let aucunCompteur = "Aucun compteur n'est ouvert à votre nom pour le moment."
    public static let aucunEngagement = "Aucun engagement n'est enregistré à votre nom."
    public static let aucunEtat = "Aucun état de service n'est préparé à votre nom pour ce mois."
    public static let regimeNonFixe = "Le régime de cet engagement n'est pas encore fixé : voyez le secrétariat."
    public static let contestationEnvoyee = "Votre contestation est enregistrée : la gestion va vous répondre."
    public static let aideContestation = "Expliquez ce qui ne va pas (3 à 300 caractères). Rien n'est modifié tant que la gestion n'a pas répondu."
    public static let etatFige = "Cet état est arrêté : il ne se modifie plus. Voyez la gestion pour toute correction."

    private static let mois = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                               "septembre", "octobre", "novembre", "décembre"]

    private static func composants(_ iso: String) -> (Int, Int, Int)? {
        let p = iso.split(separator: "-")
        guard p.count == 3, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]), (1...12).contains(m), (1...31).contains(j) else { return nil }
        return (a, m, j)
    }

    /// « décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle.
    public static func moisEnLettres(_ iso: String) -> String {
        guard let (a, m, _) = composants(iso) else { return iso }
        return "\(mois[m - 1]) \(a)"
    }

    /// « 3 décembre 2026 » ; une date illisible est rendue telle quelle.
    public static func date(_ iso: String) -> String {
        guard let (a, m, j) = composants(iso) else { return iso }
        return "\(j) \(mois[m - 1]) \(a)"
    }

    private static func iso(_ a: Int, _ m: Int) -> String { String(format: "%04d-%02d-01", a, m) }

    /// Premier jour du mois de `iso`, `AAAA-MM-01`.
    public static func premierDuMois(_ jour: Date, calendrier: Calendar = .current) -> String {
        let c = calendrier.dateComponents([.year, .month], from: jour)
        return iso(c.year ?? 1970, c.month ?? 1)
    }

    /// Premier jour du mois précédent ; une date illisible est rendue telle quelle.
    public static func moisPrecedent(_ s: String) -> String {
        guard let (a, m, _) = composants(s) else { return s }
        return m == 1 ? iso(a - 1, 12) : iso(a, m - 1)
    }

    /// Premier jour du mois suivant ; une date illisible est rendue telle quelle.
    public static func moisSuivant(_ s: String) -> String {
        guard let (a, m, _) = composants(s) else { return s }
        return m == 12 ? iso(a + 1, 1) : iso(a, m + 1)
    }

    /// Solde en millièmes : « 12,5 jours », « -3,25 heures ». Singulier à 1 exactement.
    public static func phraseSolde(_ s: MonSolde) -> String {
        let signe = s.soldeMilli < 0 ? "-" : ""
        let a = s.soldeMilli.magnitude
        let entier = a / 1000
        var reste = String(a % 1000)
        reste = String(repeating: "0", count: 3 - reste.count) + reste
        while reste.hasSuffix("0") { reste.removeLast() }
        let nombre = reste.isEmpty ? "\(entier)" : "\(entier),\(reste)"
        let unite: String
        switch s.unite {
        case "jours": unite = a == 1000 ? "jour" : "jours"
        case "heures": unite = a == 1000 ? "heure" : "heures"
        default: unite = s.unite
        }
        return "\(signe)\(nombre) \(unite)"
    }

    private static func repli(_ code: String) -> String { code.replacingOccurrences(of: "_", with: " ") }

    public static func libelleNature(_ code: String) -> String {
        switch code {
        case "aed": return "Assistant d'éducation"
        case "aesh": return "Accompagnant d'élèves en situation de handicap"
        case "maitre_contractuel": return "Maître contractuel"
        case "maitre_delegue": return "Maître délégué"
        case "salarie_ogec": return "Salarié de l'OGEC"
        case "agent_collectivite": return "Agent de la collectivité"
        case "benevole": return "Bénévole"
        default: return repli(code)
        }
    }

    public static func libelleRegime(_ code: String) -> String {
        switch code {
        case "droit_prive_ccn": return "Droit privé, convention collective"
        case "droit_prive_code_travail": return "Droit privé, Code du travail"
        case "droit_public_contractuel": return "Contractuel de droit public"
        case "agent_public_etat": return "Agent public de l'État"
        case "fonctionnaire_territorial": return "Fonctionnaire territorial"
        case "maitre_agree_contrat_simple": return "Maître agréé, contrat simple"
        case "volontaire": return "Volontaire"
        case "benevole": return "Bénévole"
        default: return repli(code)
        }
    }

    public static func libellePayeur(_ code: String) -> String {
        switch code {
        case "organisme_gestion": return "l'organisme de gestion (OGEC)"
        case "etat_rectorat": return "l'État (rectorat)"
        case "etat_dsden": return "l'État (DSDEN)"
        case "eple_mutualisateur": return "l'EPLE mutualisateur"
        case "eple_lui_meme": return "l'EPLE lui-même"
        case "dgfip_paye_a_facon": return "la DGFiP (paye à façon)"
        case "collectivite": return "la collectivité"
        case "aucun": return "personne (pas de rémunération)"
        default: return repli(code)
        }
    }

    public static func libelleTraitement(_ code: String) -> String {
        switch code {
        case "paie": return "ScolIA calcule la paie"
        case "suivi_etat": return "ScolIA suit et transmet un état à l'employeur payeur"
        case "suivi": return "ScolIA suit seulement"
        case "rien": return "Aucun traitement"
        default: return "Traitement inconnu"
        }
    }

    /// Une phrase, sans montant, de qui me paie ; invite à voir le secrétariat tant que le régime n'est pas fixé.
    public static func phraseEngagement(_ e: MonEngagement) -> String {
        guard let r = e.regimeJuridique, let p = e.payeurType, let t = e.traitement else { return regimeNonFixe }
        return "\(libelleRegime(r)) · payé par \(libellePayeur(p)) · \(libelleTraitement(t))"
    }

    public static func phrasePeriode(_ e: MonEngagement) -> String {
        if let au = e.au { return "du \(date(e.du)) au \(date(au))" }
        return "depuis le \(date(e.du))"
    }

    public static func libelleEtat(_ code: String) -> String {
        switch code {
        case "prepare": return "Préparé"
        case "controle": return "Contrôlé"
        case "arrete": return "Arrêté"
        case "remis": return "Remis"
        case "accuse": return "Accusé de réception reçu"
        default: return "État inconnu"
        }
    }

    public static func libelleNatureLigne(_ code: String) -> String {
        switch code {
        case "service_fait": return "Service fait"
        case "absence": return "Absence"
        case "conge_paye": return "Congé payé"
        case "greve": return "Grève"
        case "autorisation_absence": return "Autorisation d'absence"
        case "formation": return "Formation"
        case "hse": return "Heures supplémentaires effectives"
        case "suppleance": return "Suppléance"
        default: return "Autre"
        }
    }

    /// « Absence du 3 décembre 2026 au 4 décembre 2026 · 3,50 h » ; une seule date si la ligne tient en un jour.
    public static func phraseLigne(_ l: LigneEtatService) -> String {
        let periode = l.du == l.au ? "le \(date(l.du))" : "du \(date(l.du)) au \(date(l.au))"
        var h = ""
        if let c = l.heuresCentiemes {
            let reste = c % 100
            h = " · \(c / 100),\(reste < 10 ? "0" : "")\(reste) h"
        }
        let q = l.quantite.map { " · quantité \($0)" } ?? ""
        return "\(libelleNatureLigne(l.natureCode)) \(periode)\(h)\(q)"
    }

    /// On ne conteste que tant que l'état n'est pas arrêté.
    public static func contestable(_ e: MonEtatService) -> Bool { e.etat == "prepare" || e.etat == "controle" }

    /// Objet libre : 3 à 300 caractères (le serveur revérifie).
    public static func objetValide(_ o: String) -> Bool { (3...300).contains(o.trimmingCharacters(in: .whitespacesAndNewlines).count) }
}
