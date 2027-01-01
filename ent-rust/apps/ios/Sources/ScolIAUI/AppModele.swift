#if os(iOS)
import Foundation
import Observation
import ScolIACore
#if canImport(WidgetKit)
import WidgetKit
#endif

/// État global : établissement actif, session, verrou.
@MainActor
@Observable
public final class AppModele {
    public private(set) var rattachements: [Rattachement]
    public private(set) var actif: Rattachement?
    public private(set) var etat: EtatConnexion = .deconnecte {
        didSet {
            if case .connecte(let me, _) = etat { utilisateur.valeur = me.userId } else { utilisateur.valeur = "-" }
        }
    }
    public var verrouille = true
    public private(set) var occupe = false
    public var erreur: String?
    /// 426 `appli.trop_ancienne` (§5.3) : dès qu'une réponse le dit, seul l'écran de mise à jour s'affiche.
    public var miseAJourRequise: String?
    /// Invitation d'agent ouverte par un lien (MB3c) : le jeton ne vit qu'en mémoire, jamais sur disque.
    public private(set) var invitation: InvitationEnCours?
    /// M5 (MB1) : aucun code sur l'appareil ; la coquille l'affiche en bandeau.
    public var appareilSansVerrou = false
    public private(set) var client: ApiClient?
    /// Clés d'idempotence gardées par intention pour les nouveaux essais (§5.5).
    @ObservationIgnored public let cles = ClesIntention()
    public private(set) var lecteur: LecteurHorsLigne?

    /// Phrases de l'interface dans la langue choisie (socle 29) ; `nil` : français. Jamais gardé sur l'appareil.
    public private(set) var dictionnaire: Dictionnaire?
    /// Change quand un réglage du portail est modifié : l'accueil se relit.
    public var versionPortail = 0

    /// Portes, modules fermés, lecture seule (socle 28) ; `nil` : pas encore lu, rien n'est retiré.
    public private(set) var ouverture: SessionPortail?

    /// À l'ouverture de la coquille : sans réseau, l'appli reste telle quelle et le serveur garde le dernier mot.
    public func lireOuverture() async {
        guard let c = client else { return }
        if let o = try? await c.sessionPortail() { ouverture = o }
    }

    /// Au mieux, après l'accueil : langue, nombre du widget, ouverture comptée. Une panne ici ne se voit pas.
    public func actualiserPortail() async {
        guard let c = client else { return }
        if let d = try? await c.dictionnairePortail() { dictionnaire = d }
        if let l = try? await c.aFaire() { publierWidget(l.compteur ?? 0) }
        try? await c.mesurerPortail("accueil")
    }

    private func publierWidget(_ nombre: Int?) {
        Portail.ecrireWidget(nombre)
        #if canImport(WidgetKit)
        WidgetCenter.shared.reloadAllTimelines()
        #endif
    }

    private func oublierPortail() {
        dictionnaire = nil
        ouverture = nil
        publierWidget(nil)
    }

    /// AS10 : gestes d'appel pris sans réseau, gardés chiffrés sur le téléphone jusqu'à minuit, effacés à la fin de la session
    /// (R-AS32). Relu au démarrage, réécrit après chaque geste ou envoi.
    public var journalAppel = JournalAppelHorsLigne()
    private static let cleJournalAppel = "appel.hors_ligne.journal"

    /// Exclusions de cours dont l'envoi a échoué (élève → nom) : en mémoire seulement, rappelées sur l'écran d'appel.
    public var exclusionsNonTransmises: [String: String] = [:]

    /// Pointages de retenue pris sans réseau : mêmes règles que le journal d'appel (chiffré, minuit, fin de session).
    public var journalRetenue = JournalRetenue()
    private static let cleJournalRetenue = "retenue.hors_ligne.journal"

    public func enregistrerJournalRetenue() {
        guard journalRetenue.nbEnAttente() > 0, let data = try? journalRetenue.exporter() else {
            cache.effacer(Self.cleJournalRetenue)
            return
        }
        let maintenant = Date()
        let minuit = Calendar.current.startOfDay(for: maintenant).addingTimeInterval(24 * 3600)
        cache.ecrire(Self.cleJournalRetenue, EntreeCache(json: data, horodatage: maintenant, expire: minuit))
    }

    private func relireJournalRetenue() {
        guard let e = cache.lire(Self.cleJournalRetenue) else { return }
        if e.echue(Date()) || (try? journalRetenue.importer(e.json)) == nil { cache.effacer(Self.cleJournalRetenue) }
    }

    /// Garde les listes d'appel du jour (chiffrées, jusqu'à minuit) ; sans réseau ou sans droit, rien ne change.
    public func preparerAppels() async {
        _ = try? await lecteur?.lire(AppelHorsLigne.cheminPreparation, [AppelPrepare].self)
    }

    public func enregistrerJournalAppel() {
        guard journalAppel.nbEnAttente() > 0, let data = try? journalAppel.exporter() else {
            cache.effacer(Self.cleJournalAppel)
            return
        }
        let maintenant = Date()
        let minuit = Calendar.current.startOfDay(for: maintenant).addingTimeInterval(24 * 3600)
        cache.ecrire(Self.cleJournalAppel, EntreeCache(json: data, horodatage: maintenant, expire: minuit))
    }

    private func relireJournalAppel() {
        guard let e = cache.lire(Self.cleJournalAppel) else { return }
        if e.echue(Date()) || (try? journalAppel.importer(e.json)) == nil { cache.effacer(Self.cleJournalAppel) }
    }

    /// `garderExamen` : session expirée, les pointages d'examen non partis restent sur le téléphone pour la même personne.
    private func effacerJournalAppel(garderExamen: Bool = false) {
        journalAppel.toutEffacer()
        journalRetenue.toutEffacer()
        cache.effacer(Self.cleJournalRetenue)
        exclusionsNonTransmises = [:]
        cache.effacer(Self.cleJournalAppel)
        journalNuit.toutEffacer()
        cache.effacer("internat.appel_nuit.journal")
        journalExamen.toutEffacer()
        if !garderExamen, let cle = cleJournalExamen() { cache.effacer(cle) }
        effacerSelf()
        effacerVoyages()
    }

    /// Appel de nuit à l'internat (I10) : pointages pris sans réseau, chiffrés, 24 h au plus.
    public let journalNuit = JournalAppelNuit()

    public func enregistrerJournalNuit() {
        guard !journalNuit.enAttente().isEmpty, let data = try? journalNuit.exporter() else {
            cache.effacer("internat.appel_nuit.journal")
            return
        }
        let maintenant = Date()
        cache.ecrire("internat.appel_nuit.journal", EntreeCache(json: data, horodatage: maintenant, expire: maintenant.addingTimeInterval(DureeCache.max)))
    }

    public func relireJournalNuit() {
        guard journalNuit.enAttente().isEmpty, let e = cache.lire("internat.appel_nuit.journal") else { return }
        if e.echue(Date()) || (try? journalNuit.importer(e.json)) == nil { cache.effacer("internat.appel_nuit.journal") }
    }

    /// Émargement d'examen (EXA-421) : gestes pris sans réseau, chiffrés sur le téléphone, 48 h au plus (délai du serveur).
    public let journalExamen = JournalExamen()
    private static let cleJournalExamen = "journal-emargement-examen"

    /// Une copie par personne et par établissement : nulle hors session.
    private func cleJournalExamen() -> String? { proprietaireFiches.map { "\(Self.cleJournalExamen)|\($0)" } }

    public func enregistrerJournalExamen() {
        guard let cle = cleJournalExamen() else { return }
        guard !journalExamen.enAttente().isEmpty, let data = try? journalExamen.exporter() else {
            cache.effacer(cle)
            return
        }
        let maintenant = Date()
        cache.ecrire(cle, EntreeCache(json: data, horodatage: maintenant, expire: maintenant.addingTimeInterval(2 * DureeCache.max)))
    }

    public func relireJournalExamen() {
        guard journalExamen.enAttente().isEmpty, let cle = cleJournalExamen(), let e = cache.lire(cle) else { return }
        if e.echue(Date()) || (try? journalExamen.importer(e.json)) == nil { cache.effacer(cle) }
    }

    /// Self sans réseau (socle 40, R10) : passages gardés (48 h) et liste du jour, chiffrés sur le téléphone.
    public let journalSelf = JournalSelf()

    public func enregistrerJournalSelf() {
        guard !journalSelf.enAttente().isEmpty, let data = try? journalSelf.exporter() else {
            cache.effacer("repas.self.journal")
            return
        }
        let maintenant = Date()
        cache.ecrire("repas.self.journal", EntreeCache(json: data, horodatage: maintenant,
                                                       expire: maintenant.addingTimeInterval(SelfRestauration.validiteGeste),
                                                       plafond: SelfRestauration.validiteGeste))
    }

    public func relireJournalSelf() {
        guard journalSelf.enAttente().isEmpty, let e = cache.lire("repas.self.journal") else { return }
        if e.echue(Date()) || (try? journalSelf.importer(e.json)) == nil { cache.effacer("repas.self.journal") }
    }

    /// La liste du jour du self, effacée à la fin du jour (`expireLe`, donné par le serveur).
    public func garderListeSelf(_ brut: Data, expireLe: String) {
        let maintenant = Date()
        let expire = ISO8601DateFormatter().date(from: expireLe) ?? maintenant.addingTimeInterval(12 * 3600)
        cache.ecrire("repas.self.liste", EntreeCache(json: brut, horodatage: maintenant, expire: expire))
    }

    public func listeSelfGardee() -> ListeSelf? {
        guard let e = cache.lire("repas.self.liste") else { return nil }
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        if e.echue(Date()) { cache.effacer("repas.self.liste"); return nil }
        guard let l = try? d.decode(ListeSelf.self, from: e.json), String(l.jour.prefix(10)) == Cantine.aujourdhui() else { return nil }
        return l
    }

    public func effacerListeSelf() { cache.effacer("repas.self.liste") }

    /// M12 : brouillon d'une réponse, gardé chiffré sur le téléphone (24 h au plus, effacé à la déconnexion).
    public func brouillonMessage(_ filId: String) -> String {
        guard let e = cache.lire("brouillon-msg:\(monUserId ?? "")-\(filId)"), !e.echue(Date()) else { return "" }
        return String(data: e.json, encoding: .utf8) ?? ""
    }

    public func garderBrouillonMessage(_ filId: String, _ texte: String) {
        let cle = "brouillon-msg:\(monUserId ?? "")-\(filId)"
        if texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            cache.effacer(cle)
        } else {
            let maintenant = Date()
            cache.ecrire(cle, EntreeCache(json: Data(texte.utf8), horodatage: maintenant,
                                          expire: maintenant.addingTimeInterval(DureeCache.max)))
        }
    }

    /// SOC-303 : brouillon d'un signalement non envoyé, chiffré, 24 h au plus, effacé à l'envoi et à la déconnexion.
    public func brouillonPreoccupation() -> String {
        guard let e = cache.lire("brouillon-preoccupation:\(monUserId ?? "")"), !e.echue(Date()) else { return "" }
        return String(data: e.json, encoding: .utf8) ?? ""
    }

    public func garderBrouillonPreoccupation(_ texte: String) {
        let cle = "brouillon-preoccupation:\(monUserId ?? "")"
        if texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            cache.effacer(cle)
        } else {
            let maintenant = Date()
            cache.ecrire(cle, EntreeCache(json: Data(texte.utf8), horodatage: maintenant,
                                          expire: maintenant.addingTimeInterval(DureeCache.max)))
        }
    }

    private func effacerSelf() {
        journalSelf.vider()
        cache.effacer("repas.self.journal")
        cache.effacer("repas.self.liste")
        // Le QR d'un élève ne reste pas sur un téléphone partagé après sa déconnexion.
        cache.effacer("repas.qr")
    }

    /// QR de repas de l'élève, gardés quelques jours pour le présenter sans réseau.
    public func garderQrRepas(_ brut: Data) {
        let maintenant = Date()
        let duree: TimeInterval = 5 * 24 * 3600
        cache.ecrire("repas.qr", EntreeCache(json: brut, horodatage: maintenant, expire: maintenant.addingTimeInterval(duree), plafond: duree))
    }

    public func qrRepasGardes() -> [QrRepas]? {
        guard let e = cache.lire("repas.qr"), !e.echue(Date()) else { return nil }
        return try? JSONDecoder().decode([QrRepas].self, from: e.json)
    }

    /// Voyages (VOY-203, CV-41) : appels d'étape pris sans réseau et fiches d'appel, gardés chiffrés jusqu'à 14 jours (un séjour
    /// sans réseau), effacés à la fin de la session.
    public var journalAppelsVoyage = JournalAppelsVoyage()

    public func enregistrerJournalAppelsVoyage() {
        guard !journalAppelsVoyage.estVide(), let data = try? journalAppelsVoyage.exporter() else {
            cache.effacer(AppelsVoyage.cleJournal)
            return
        }
        let maintenant = Date()
        cache.ecrire(AppelsVoyage.cleJournal, EntreeCache(json: data, horodatage: maintenant,
                                                          expire: maintenant.addingTimeInterval(DureeCache.plafondVoyage),
                                                          plafond: DureeCache.plafondVoyage))
    }

    private func relireJournalAppelsVoyage() {
        guard let e = cache.lire(AppelsVoyage.cleJournal) else { return }
        if e.echue(Date()) || (try? journalAppelsVoyage.importer(e.json)) == nil { cache.effacer(AppelsVoyage.cleJournal) }
    }

    /// Envoie les appels en attente de **toutes** les sorties, même terminées. Appelé à l'ouverture, au retour au premier plan
    /// et par l'écran Voyages ; sur erreur, rien ne quitte le téléphone.
    @MainActor @discardableResult
    public func envoyerAppelsVoyage() async -> EnvoiAppels {
        guard let c = client, case .connecte = etat, journalAppelsVoyage.nbEnAttente() > 0 else { return EnvoiAppels() }
        let e = await envoyerAppelsEnAttente(
            journal: { self.journalAppelsVoyage },
            appliquer: { sortie, r in
                let b = self.journalAppelsVoyage.appliquerReponse(sortieId: sortie, r)
                self.enregistrerJournalAppelsVoyage()
                return b
            },
            envoyer: { sortie, lot in try await c.envoyerAppelsEtape(sortie, lot) })
        if case .nonAuthentifie? = e.erreur as? ErreurApi { sessionPerdue() }
        if case .appliTropAncienne(let m)? = e.erreur as? ErreurApi { miseAJourRequise = m }
        return e
    }

    /// Fiche d'appel en cache (hors ligne), `nil` si absente ou échue : la fiche et l'instant où elle a été prise.
    public func ficheAppelEnCache(_ sortieId: String) -> (fiche: FicheAppelVoyage, prise: Date)? {
        guard let e = cache.lire(AppelsVoyage.cleFiche(sortieId)) else { return nil }
        if e.echue(Date()) { cache.effacer(AppelsVoyage.cleFiche(sortieId)); return nil }
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        guard let f = try? d.decode(FicheAppelVoyage.self, from: e.json) else {
            cache.effacer(AppelsVoyage.cleFiche(sortieId))
            return nil
        }
        return (f, e.horodatage)
    }

    public func garderFicheAppel(_ f: FicheAppelVoyage, brut: Data) {
        let maintenant = Date()
        cache.ecrire(AppelsVoyage.cleFiche(f.sortieId), AppelsVoyage.entreeFiche(f, brut: brut, maintenant: maintenant))
        // Index des sorties dont la fiche est sur le téléphone : l'écran hors ligne n'a pas la liste du serveur.
        var index = fichesAppelEnCache().filter { $0.id != f.sortieId }
        index.append((id: f.sortieId, titre: f.titre))
        cache.ecrire(AppelsVoyage.cleIndex, EntreeCache(json: AppelsVoyage.encoderIndex(Array(index.suffix(20))), horodatage: maintenant,
                                                        expire: maintenant.addingTimeInterval(DureeCache.plafondVoyage),
                                                        plafond: DureeCache.plafondVoyage))
    }

    /// Sorties dont la fiche d'appel est encore valide sur le téléphone : (identifiant, titre).
    public func fichesAppelEnCache() -> [(id: String, titre: String)] {
        guard let e = cache.lire(AppelsVoyage.cleIndex), !e.echue(Date()) else { return [] }
        return AppelsVoyage.decoderIndex(e.json).filter { ficheAppelEnCache($0.id) != nil }
    }

    /// Santé (SAN-223) : fiches d'urgence des sorties que j'encadre, chiffrées (CryptoKit, clé au Keychain), exclues des
    /// sauvegardes, effacées à l'heure donnée par le serveur, à la fin de la session et, avec le réseau, à la clôture ou au retrait.
    @ObservationIgnored public let coffreFiches: CoffreFichesSecours
    /// Incrémenté à chaque changement du coffre, pour faire relire les écrans.
    public private(set) var versionFiches = 0
    /// Fiches ouvertes sans session active (pas de réseau au démarrage), après déverrouillage de l'appareil.
    public var fichesHorsSession = false

    private var proprietaireFiches: String? {
        guard let id = actif?.id, case .connecte(let me, _) = etat else { return nil }
        return "\(id)|\(me.userId)"
    }

    /// Mes fiches ; hors session : celles gardées pour cet établissement (la déconnexion et le 401 les ont sinon effacées).
    public func prefixeFiches() -> String { proprietaireFiches ?? "\(actif.map { "\($0.id)" } ?? "")|" }

    /// `false` : l'heure d'effacement est passée, rien n'est gardé. Les erreurs du serveur remontent à l'écran.
    public func telechargerFiches(_ sortieId: String) async throws -> Bool {
        guard let c = client, let proprietaire = proprietaireFiches else { return false }
        let r = try await c.fichesSecours(sortieId)
        // La session a pu finir pendant la requête : on ne garde rien après un effacement.
        guard proprietaireFiches == proprietaire else { return false }
        let garde = coffreFiches.garder(proprietaire: proprietaire, r)
        versionFiches += 1
        return garde
    }

    public func effacerFiches(_ sortieId: String) {
        coffreFiches.effacer(sortieId)
        versionFiches += 1
    }

    public func verifierFiches() async {
        guard let c = client, case .connecte = etat else { return }
        do {
            if try await coffreFiches.verifier(prefixe: prefixeFiches(), client: c) { versionFiches += 1 }
        } catch ErreurApi.nonAuthentifie {
            sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            miseAJourRequise = m
        } catch {
            // Vérification de fond : l'heure d'effacement reste la limite.
        }
    }

    private func effacerVoyages() {
        coffreFiches.toutEffacer()
        fichesHorsSession = false
        versionFiches += 1
        journalAppelsVoyage.toutEffacer()
        cache.effacer(AppelsVoyage.cleJournal)
        cache.effacer(AppelsVoyage.cleIndex)
    }

    @ObservationIgnored private var service: ServiceConnexion?
    /// Utilisateur courant lisible hors du fil principal (clé du cache hors ligne).
    @ObservationIgnored private let utilisateur = Boite()
    @ObservationIgnored private let cache = CacheFichiers()
    @ObservationIgnored private let passkey = PasskeyApple()
    @ObservationIgnored private let signataire = SignataireSecureEnclave()
    @ObservationIgnored public let lecteurLiens: LecteurRattachement
    @ObservationIgnored private let defauts = UserDefaults.standard

    public var dernierEmail: String { defauts.string(forKey: "email") ?? "" }

    /// `X-ScolIA-Appli` (§5.2) : plateforme et version de l'appli, aucun identifiant d'appareil.
    @ObservationIgnored private let appli: String = {
        let info = Bundle.main.infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? "0.0.0"
        let build = info?["CFBundleVersion"] as? String ?? "0"
        return ApiClient.valeurAppli(plateforme: "ios", version: version, build: build)
    }()

    @ObservationIgnored private let modeLabo: Bool

    /// Jeton de notification (APNs) fourni par l'appli ; par défaut aucun.
    @ObservationIgnored private let push: FournisseurPush

    public init(modeLabo: Bool = false, push: FournisseurPush = PushInactif()) {
        self.modeLabo = modeLabo
        self.push = push
        lecteurLiens = LecteurRattachement(modeLabo: modeLabo)
        // DA1 : aucune lecture échue ne survit au démarrage.
        cache.purgerEchues(Date())
        coffreFiches = CoffreFichesSecours(cache: cache, chiffre: ChiffreFichesKeychain())
        // Le Keychain survit à la désinstallation : au premier lancement, on repart de zéro.
        if !UserDefaults.standard.bool(forKey: "deja_lance") {
            CoffreKeychain.toutEffacer()
            ChiffreFichesKeychain().detruireCle()
            UserDefaults.standard.set(true, forKey: "deja_lance")
        }
        let liste = (defauts.data(forKey: "rattachements")).flatMap { try? JSONDecoder().decode([Rattachement].self, from: $0) } ?? []
        rattachements = liste
        actif = liste.first { $0.id == defauts.string(forKey: "actif") } ?? liste.first
        // Après l'initialisation de toutes les propriétés stockées (appel de méthode sur `self`).
        relireJournalAppel()
        relireJournalRetenue()
        relireJournalAppelsVoyage()
        if let a = actif {
            configurer(a)
            reprendre()
        }
    }

    /// Branchement sans réseau, sans Keychain ni session pour les captures d'écran de la CI (`ScolIAUITests`) :
    /// équivalent de `brancherPourTest` côté Android. Jamais appelé par l'appli.
    public func brancherPourCaptures(_ r: Rattachement, client c: ApiClient, lecteur l: LecteurHorsLigne, etat e: EtatConnexion, verrouille v: Bool = false) {
        rattachements = [r]
        actif = r
        client = c
        lecteur = l
        etat = e
        verrouille = v
    }

    private func configurer(_ r: Rattachement) {
        let coffre = CoffreKeychain(etablissement: r.id)
        let c = ApiClient(baseURL: r.baseURL, transport: TransportURLSession(autoriserHttp: modeLabo), jeton: { coffre.lire() }, etablissementIdLabo: r.etablissementIdLabo, appli: appli,
                       signataire: signataire)
        client = c
        service = ServiceConnexion(client: c, coffre: coffre, cache: cache, passkey: passkey,
                                   push: push, memoirePush: MemoirePushDefauts(etablissement: r.id))
        let id = r.id
        let u = utilisateur
        lecteur = LecteurHorsLigne(client: c, cache: cache, prefixe: { "\(id)|\(u.valeur)" }, baux: Baux(client: c))
    }

    private func sauver() {
        // Les codes d'invitation ne sont pas conservés.
        let propres = rattachements.map { var r = $0; r.invitation = nil; return r }
        defauts.set(try? JSONEncoder().encode(propres), forKey: "rattachements")
        defauts.set(actif?.id, forKey: "actif")
    }

    public func rattacher(_ saisie: String) {
        action {
            switch self.lecteurLiens.lire(saisie) {
            case .refuse(let raison): self.erreur = raison
            case .ok(var r):
                let sonde = ApiClient(baseURL: r.baseURL, transport: TransportURLSession(autoriserHttp: self.modeLabo), jeton: { nil }, etablissementIdLabo: r.etablissementIdLabo, appli: self.appli)
                do {
                    r.nom = try await sonde.etablissementDeLAdresse().nom
                } catch ErreurApi.introuvable(_) where r.etablissementIdLabo != nil {
                    // Labo local sans sous-domaine : on garde le nom provisoire.
                }
                self.rattachements = self.rattachements.filter { $0.id != r.id } + [r]
                self.choisir(r)
                // MB3c : un lien d'invitation d'agent (jeton de forme exacte) ouvre l'écran d'acceptation.
                if let j = r.invitation?.trimmingCharacters(in: .whitespacesAndNewlines), ParcoursInvitation.jetonValide(j) {
                    self.ouvrirInvitation(j)
                }
            }
        }
    }

    /// Aperçu sans effet de l'invitation ; toute invitation non valide reçoit la même réponse du serveur.
    public func ouvrirInvitation(_ jeton: String) {
        invitation = InvitationEnCours(jeton: jeton)
        action {
            let a = try await self.client!.consulterInvitationAgent(jeton: jeton)
            self.invitation = InvitationEnCours(jeton: jeton, apercu: a)
        }
    }

    /// Nouvelle identité : sans session. Identité existante : avec la session de ce compte et confirmation explicite.
    public func accepterInvitation(_ corps: InvitationAgentAcceptation) {
        action {
            guard let inv = self.invitation else { return }
            let r = try await self.client!.accepterInvitationAgent(jeton: inv.jeton, corps, authentifie: corps.confirmerRattachement)
            self.invitation = InvitationEnCours(jeton: inv.jeton, apercu: inv.apercu, acceptee: r)
        }
    }

    public func fermerInvitation() {
        invitation = nil
        erreur = nil
    }

    public func choisir(_ r: Rattachement) {
        // 426 : propre à un serveur ; changer d'établissement repart sans l'écran de mise à jour.
        miseAJourRequise = nil
        actif = r
        oublierPortail()
        etat = .deconnecte
        sauver()
        configurer(r)
        reprendre()
    }

    /// Retire l'établissement : session révoquée au mieux, puis jeton, cache et e-mail effacés.
    public func oublier(_ r: Rattachement) {
        let s = actif?.id == r.id ? service : nil
        let coffre = CoffreKeychain(etablissement: r.id)
        let c = cache
        effacerJournalAppel()
        Task {
            await s?.deconnexion() // lit le jeton avant de l'effacer
            coffre.effacer()
            c.toutEffacer()
            MemoirePushDefauts(etablissement: r.id).effacer()
        }
        defauts.removeObject(forKey: "email")
        rattachements.removeAll { $0.id == r.id }
        if actif?.id == r.id {
            actif = rattachements.first
            oublierPortail()
            etat = .deconnecte
            if let a = actif { configurer(a) }
        }
        sauver()
    }

    @ObservationIgnored private var reprise: Task<Void, Never>?

    /// Retour au premier plan : purge des lectures échues (minuit passé pendant l'arrière-plan, DA1).
    public func auPremierPlan() {
        cache.purgerEchues(Date())
        Task { @MainActor [self] in
            await envoyerAppelsVoyage()
            await verifierFiches()
        }
        actualiserPush()
    }

    /// Notifications : réinscrit l'appareil (jeton renouvelé, appareil « vu » récemment côté serveur). Au mieux.
    public func actualiserPush() {
        guard case .connecte = etat, let s = service else { return }
        Task { await s.actualiserPush() }
    }

    /// Écran demandé par le toucher d'une notification (`cible`), consommé par la coquille une fois connecté.
    public var cibleNotification: String?
    public func ouvrirDepuisPush(_ cible: String) { cibleNotification = cible }

    /// Reprise de session ; annule une reprise en cours pour un autre établissement.
    /// Gestes gardés sur le téléphone et non envoyés (écran « Sur ce téléphone »).
    public func gestesNonEnvoyes() -> Int {
        relireJournalNuit()
        relireJournalExamen()
        return journalAppel.nbEnAttente() + journalRetenue.nbEnAttente() + journalAppelsVoyage.nbEnAttente()
            + journalNuit.enAttente().count + journalExamen.enAttente().count
    }

    /// Non nul : une déconnexion demandée attend confirmation, avec ce nombre de gestes pas encore envoyés.
    public var deconnexionAConfirmer: Int?

    /// MB7 : tout effacer (ordre à distance, ou geste de la personne) : lectures, journaux et fiches de secours.
    public func effacerHorsLigne() {
        effacerJournalAppel()
        cache.toutEffacer()
    }

    /// MB7 : la direction a ordonné d'effacer ce téléphone. Réseau indisponible : l'ordre reste en attente.
    private func executerPurges() async {
        guard let c = client, case .connecte = etat else { return }
        if let n = try? await Baux.executerPurges(c, effacerTout: { self.effacerHorsLigne() }), n > 0 {
            erreur = "Les données hors ligne de ce téléphone ont été effacées à la demande de l'établissement."
        }
    }

    public func reprendre() {
        reprise?.cancel()
        lecteur?.purger()
        let s = service
        let cible = actif?.id
        reprise = Task { @MainActor [self] in
            do {
                let e = try await s?.reprendre() ?? .deconnecte
                if !Task.isCancelled, actif?.id == cible {
                    etat = e
                    await executerPurges()
                    await envoyerAppelsVoyage()
                    await verifierFiches()
                }
            } catch ErreurApi.horsLigne {
                erreur = "Pas de connexion au serveur. Réessayez quand le réseau revient."
            } catch ErreurApi.appliTropAncienne(let m) {
                miseAJourRequise = m
            } catch {
                if !Task.isCancelled { erreur = error.localizedDescription }
            }
        }
    }

    /// MB12 : appareil partagé entre agents (session courte, adresse non retenue).
    public private(set) var postePartage = UserDefaults.standard.bool(forKey: "poste_partage")

    public func reglerPostePartage(_ v: Bool) {
        action {
            if v { try await self.client!.passerEnPostePartage() }
            self.defauts.set(v, forKey: "poste_partage")
            self.postePartage = v
        }
    }

    private func appliquerPostePartage() async throws {
        if postePartage, case .connecte = etat { try await client!.passerEnPostePartage() }
    }

    public func connexionPasskey(_ email: String) {
        defauts.set(email.trimmingCharacters(in: .whitespaces), forKey: "email")
        action { self.etat = try await self.service!.connexionPasskey(email: email); self.verrouille = false; try await self.appliquerPostePartage() }
    }

    public func connexionMotDePasse(_ email: String, _ mdp: String) {
        defauts.set(email.trimmingCharacters(in: .whitespaces), forKey: "email")
        action { self.etat = try await self.service!.connexionMotDePasse(email: email, motDePasse: mdp); self.verrouille = false; try await self.appliquerPostePartage() }
    }

    public func secondFacteur(_ defi: PasskeyChallenge) { action { self.etat = try await self.service!.terminerPasskey(defi); self.verrouille = false; try await self.appliquerPostePartage() } }

    /// Signature d'un défi passkey du serveur (mandat SEPA) avec la passkey de l'appareil.
    public func signerDefi(_ options: JSONValue) async throws -> [String: Any] { try await service!.signerDefi(options) }

    public func enroler(_ mdp: String) {
        action {
            try await self.service!.enrolerPasskey(motDePasse: mdp, nom: "iPhone")
            self.etat = try await self.service!.reprendre()
        }
    }

    public func deconnexion() {
        let attente = gestesNonEnvoyes()
        if attente > 0 { deconnexionAConfirmer = attente } else { deconnecter() }
    }

    public func confirmerDeconnexion() {
        deconnexionAConfirmer = nil
        deconnecter()
    }

    private func deconnecter() {
        effacerJournalAppel()
        action {
            await self.service?.deconnexion()
            self.oublierPortail()
            if self.postePartage { self.defauts.removeObject(forKey: "email") }
            self.etat = .deconnecte
        }
    }

    /// Session refusée (révoquée à distance, expirée) : tout est oublié localement.
    public func sessionPerdue() {
        effacerJournalAppel(garderExamen: true)
        service?.oublier()
        oublierPortail()
        etat = .deconnecte
        erreur = "Votre session a pris fin. Reconnectez-vous."
    }

    private func action(_ bloc: @escaping @MainActor () async throws -> Void) {
        Task { @MainActor [self] in
            occupe = true
            erreur = nil
            defer { occupe = false }
            do {
                try await bloc()
            } catch ErreurApi.nonAuthentifie {
                sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
/// Invitation d'agent en cours d'acceptation (MB3c). Le jeton n'apparaît jamais dans `description`.
public struct InvitationEnCours: Sendable, CustomStringConvertible {
    public let jeton: String
    public var apercu: InvitationAgentApercu?
    public var acceptee: InvitationAgentAcceptee?
    public init(jeton: String, apercu: InvitationAgentApercu? = nil, acceptee: InvitationAgentAcceptee? = nil) {
        self.jeton = jeton; self.apercu = apercu; self.acceptee = acceptee
    }
    public var description: String { "InvitationEnCours(<masqué>)" }
}

/// Texte partagé entre fils, protégé par un verrou.
final class Boite: @unchecked Sendable {
    private let verrou = NSLock()
    private var v = "-"
    var valeur: String {
        get { verrou.lock(); defer { verrou.unlock() }; return v }
        set { verrou.lock(); v = newValue; verrou.unlock() }
    }
}
#endif
