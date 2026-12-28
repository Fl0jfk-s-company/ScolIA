import Foundation

// Santé : fiches d'urgence hors ligne d'une sortie (socle 34, lot S7-min, SAN-223), miroir de `FichesSecours.kt`.
// Sources : `ent-db/src/sante_s7.rs` et `sante_s2c.rs`, `POST /sante/sorties/{id}/fiches-hors-ligne` (porteur, responsable ou
// encadrant de la sortie, prête ou en cours ; remise tracée). L'appli garde **exactement la réponse du serveur**, chiffrée,
// jusqu'à `efface_apres` (retour + 24 h, 14 jours au plus) ; elle l'efface aussi à la fin de session et, dès que le réseau le
// permet, à la clôture du volet santé ou au retrait de l'encadrement. **Jamais journalisé** : les descriptions sont masquées.

private let masque = "<masqué>"

public struct ConsigneSecours: Decodable, Equatable, Identifiable, Sendable, CustomStringConvertible, CustomDebugStringConvertible {
    public let id: String
    public let eleveId: String
    public let code: String
    public let libelle: String
    public let audiences: [String]
    public let du: String
    public let au: String?
    /// Cercle de soins seulement : toujours vide pour un encadrant.
    public let source: String?
    public let motifManuelle: String?
    public let retireLe: String?
    public var description: String { masque }
    public var debugDescription: String { masque }
}

public struct TrousseSecours: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String?
    public let lieu: String
    public let porteeParEleve: Bool
    public let conservation: String
    public let etat: String
    public let peremption: String?
}

public struct NumeroSecours: Decodable, Equatable, Sendable {
    public let numero: String
    public let libelle: String
}

public struct NumerosPaysSecours: Decodable, Equatable, Sendable {
    public let pays: String
    public let general: String
    /// (libellé, numéro).
    public let services: [[String]]
}

public struct FicheSecours: Decodable, Equatable, Identifiable, Sendable, CustomStringConvertible, CustomDebugStringConvertible {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let dateNaissance: String?
    public let contexte: String
    public let niveau: String
    public let joignables: [JoignableSante]
    public let consignes: [ConsigneSecours]
    public let trousses: [TrousseSecours]
    public let conduiteATenir: String?
    public let consigneDirection: String?
    public let soinsSuspendus: String?
    public let adultesFormes: [String]
    public let numeros: [NumeroSecours]
    public let consigneGenerale: String
    /// Filigrane nominatif fourni par le serveur (nom du lecteur, date).
    public let filigrane: String
    public var id: String { eleveId }
    public var description: String { masque }
    public var debugDescription: String { masque }
}

public struct FichesSecours: Decodable, Equatable, Sendable, CustomStringConvertible, CustomDebugStringConvertible {
    public let sortieId: String
    public let titre: String
    public let effaceApres: String
    public let notePays: String?
    public let numerosPays: NumerosPaysSecours?
    public let fiches: [FicheSecours]
    public var description: String { masque }
    public var debugDescription: String { masque }
}

/// Ce que la vérification lit du récapitulatif santé : seulement la clôture du volet.
public struct VoletSortie: Decodable, Equatable, Sendable {
    public let voletClos: Bool
}

private struct SuiviSortie: Decodable {
    struct Etat: Decodable { let etat: String }
    struct Acces: Decodable { let porteur: Bool?; let encadrant: Bool? }
    let sortie: Etat
    let acces: Acces?
}

/// Réponse du serveur telle quelle (`brut`, ce qui est gardé) et sa lecture.
public struct FichesRecues: Sendable {
    public let fiches: FichesSecours
    public let brut: Data
    public init(fiches: FichesSecours, brut: Data) { self.fiches = fiches; self.brut = brut }
}

public extension ApiClient {
    func fichesSecours(_ sortieId: String) async throws -> FichesRecues {
        let brut = try await envoyer("POST", "/sante/sorties/\(seg(sortieId))/fiches-hors-ligne", corps: nil)
        let f: FichesSecours = try decoder(brut)
        return FichesRecues(fiches: f, brut: brut)
    }

    func voletSortie(_ sortieId: String) async throws -> VoletSortie {
        try await get("/sante/sorties/\(seg(sortieId))/recapitulatif")
    }
}

/// Chiffrement des fiches sur l'appareil (iOS : AES-GCM CryptoKit, clé au Keychain, `ThisDeviceOnly`).
public protocol ChiffreFiches: Sendable {
    func chiffrer(_ clair: Data) throws -> Data
    func dechiffrer(_ donnees: Data) throws -> Data
    func detruireCle()
}

public enum FichesSecoursRegles {
    public static let cleIndex = "sante.fiches_sortie.index"
    public static let mention = "Données de santé : réservées à l'encadrement de la sortie. Effacées du téléphone après le retour."

    public static func cle(_ sortieId: String) -> String { "sante.fiches_sortie.\(sortieId)" }

    static func instant(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: iso) { return d }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: iso)
    }

    /// Instant d'effacement donné par le serveur, borné à 14 jours ; `nil` si illisible ou passé : rien n'est gardé.
    public static func effacement(_ effaceApres: String, maintenant: Date) -> Date? {
        guard let fin = instant(effaceApres), fin > maintenant else { return nil }
        return min(fin, maintenant.addingTimeInterval(DureeCache.plafondVoyage))
    }

    /// Les fiches restent tant que la sortie est prête ou en cours, ou rentrée avec un volet santé encore ouvert.
    public static func aConserver(etat: String, voletClos: Bool) -> Bool {
        etat == "prete" || etat == "en_cours" || (etat == "rentree" && !voletClos)
    }

    public static func dateHeure(_ d: Date) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }
}

/// Index local (chiffré comme le reste) : aucune donnée de santé.
public struct SortieGardee: Codable, Equatable, Identifiable, Sendable {
    public let sortieId: String
    public let titre: String
    /// « établissement|utilisateur ».
    public let proprietaire: String
    public let efface: Date
    public var id: String { sortieId }
}

/// Coffre des fiches d'urgence. Il s'appuie sur le `Cache` de l'appli, donc la fin de session (`toutEffacer`) et la purge des
/// entrées échues les effacent aussi ; le contenu est en plus chiffré (`ChiffreFiches`).
public final class CoffreFichesSecours: @unchecked Sendable {
    private let cache: Cache
    private let chiffre: ChiffreFiches
    private let maintenant: @Sendable () -> Date

    public init(cache: Cache, chiffre: ChiffreFiches, maintenant: @escaping @Sendable () -> Date = { Date() }) {
        self.cache = cache
        self.chiffre = chiffre
        self.maintenant = maintenant
    }

    /// `false` : rien n'est gardé (heure d'effacement passée ou illisible, chiffrement impossible).
    public func garder(proprietaire: String, _ r: FichesRecues) -> Bool {
        let t = maintenant()
        let id = r.fiches.sortieId
        guard let fin = FichesSecoursRegles.effacement(r.fiches.effaceApres, maintenant: t),
              let scelle = try? chiffre.chiffrer(r.brut) else {
            effacer(id)
            return false
        }
        cache.ecrire(FichesSecoursRegles.cle(id), EntreeCache(json: scelle, horodatage: t, expire: fin, plafond: DureeCache.plafondVoyage))
        ecrireIndex(index().filter { $0.sortieId != id } + [SortieGardee(sortieId: id, titre: r.fiches.titre, proprietaire: proprietaire, efface: fin)])
        return true
    }

    /// Fiches encore valides ; une entrée échue ou illisible est effacée, jamais servie.
    public func lire(_ sortieId: String) -> FichesSecours? {
        let cle = FichesSecoursRegles.cle(sortieId)
        guard let e = cache.lire(cle) else { return nil }
        let t = maintenant()
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        // L'heure du serveur fait foi, même si l'entrée locale dit plus tard.
        guard !e.echue(t), let clair = try? chiffre.dechiffrer(e.json), let f = try? d.decode(FichesSecours.self, from: clair),
              FichesSecoursRegles.effacement(f.effaceApres, maintenant: t) != nil else {
            cache.effacer(cle)
            return nil
        }
        return f
    }

    /// Sorties gardées d'un propriétaire (préfixe « établissement| » ou « établissement|utilisateur »).
    public func liste(_ prefixe: String) -> [SortieGardee] {
        let tout = index()
        if tout.isEmpty { return [] }
        let vivantes = tout.filter { lire($0.sortieId) != nil }
        if vivantes.count != tout.count { ecrireIndex(vivantes) }
        return vivantes.filter { $0.proprietaire.hasPrefix(prefixe) }
    }

    public func effacer(_ sortieId: String) {
        cache.effacer(FichesSecoursRegles.cle(sortieId))
        let i = index()
        if i.contains(where: { $0.sortieId == sortieId }) { ecrireIndex(i.filter { $0.sortieId != sortieId }) }
    }

    /// Fin de session : fiches, index et clé de chiffrement.
    public func toutEffacer() {
        index().forEach { cache.effacer(FichesSecoursRegles.cle($0.sortieId)) }
        cache.effacer(FichesSecoursRegles.cleIndex)
        chiffre.detruireCle()
    }

    private func index() -> [SortieGardee] {
        guard let e = cache.lire(FichesSecoursRegles.cleIndex) else { return [] }
        guard !e.echue(maintenant()), let clair = try? chiffre.dechiffrer(e.json),
              let l = try? JSONDecoder().decode([SortieGardee].self, from: clair) else {
            cache.effacer(FichesSecoursRegles.cleIndex)
            return []
        }
        return l
    }

    private func ecrireIndex(_ l: [SortieGardee]) {
        let t = maintenant()
        guard let fin = l.map(\.efface).max(), fin > t,
              let clair = try? JSONEncoder().encode(l), let scelle = try? chiffre.chiffrer(clair) else {
            cache.effacer(FichesSecoursRegles.cleIndex)
            return
        }
        cache.ecrire(FichesSecoursRegles.cleIndex, EntreeCache(json: scelle, horodatage: t, expire: fin, plafond: DureeCache.plafondVoyage))
    }

    /// Avec le réseau : efface les fiches des sorties closes, annulées, renvoyées en préparation, ou que l'utilisateur n'encadre
    /// plus. Hors ligne ou serveur en panne : rien ne change. Une session refusée remonte à l'appelant (qui efface tout).
    /// Rend `true` si quelque chose a été effacé.
    public func verifier(prefixe: String, client: ApiClient) async throws -> Bool {
        var efface = false
        for s in liste(prefixe) {
            do {
                let suivi: SuiviSortie = try await client.get("/voyages/\(seg(s.sortieId))")
                let encadre = suivi.acces?.porteur == true || suivi.acces?.encadrant == true
                var clos = false
                if suivi.sortie.etat == "rentree" { clos = try await client.voletSortie(s.sortieId).voletClos }
                if !encadre || !FichesSecoursRegles.aConserver(etat: suivi.sortie.etat, voletClos: clos) {
                    effacer(s.sortieId)
                    efface = true
                }
            } catch let e as ErreurApi {
                switch e {
                case .interdit, .introuvable:
                    effacer(s.sortieId)
                    efface = true
                case .nonAuthentifie, .appliTropAncienne:
                    throw e
                case .horsLigne:
                    return efface
                default:
                    break // serveur en panne ou débit : on réessaiera ; l'heure d'effacement reste la limite
                }
            }
        }
        return efface
    }
}
