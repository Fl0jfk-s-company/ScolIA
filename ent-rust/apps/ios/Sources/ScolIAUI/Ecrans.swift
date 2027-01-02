#if os(iOS)
import ScolIACore
import SwiftUI

private func aujourdHui() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

/// `2026-11-06` → `06/11/2026`.
func dateFr(_ iso: String) -> String {
    let p = iso.prefix(10).split(separator: "-")
    return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : iso
}

func formatNote(_ v: Double) -> String {
    v.truncatingRemainder(dividingBy: 1) == 0 ? String(Int(v)) : String(format: "%.2f", v)
}

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

// MARK: - Chargement générique (attente, erreur, hors ligne, rafraîchissement)

struct Chargeur<T, Contenu: View>: View {
    let modele: AppModele
    let cle: String
    /// Avance pour relire sans effacer ce qui est affiché (flux de messagerie).
    var releve: Int = 0
    let charger: () async throws -> Lecture<T>
    @ViewBuilder let contenu: (T, @escaping () -> Void) -> Contenu
    @State private var lecture: Lecture<T>?
    @State private var erreur: String?
    @State private var essai = 0
    /// `.task` posé sur un `Group` s'exécute pour chaque ligne : on ne charge qu'une fois par clé.
    @State private var derniere: String?

    var body: some View {
        Group {
            if let e = erreur {
                VStack(spacing: 12) {
                    MessageErreur(texte: e)
                    Button("Réessayer") { essai += 1 }
                }
            } else if let l = lecture {
                if l.horsLigne {
                    Label("Hors ligne — données du \(l.horodatage.formatted(date: .abbreviated, time: .shortened)), en lecture seule.", systemImage: "wifi.slash")
                        .font(Academie.police(.footnote))
                }
                contenu(l.valeur) { essai += 1 }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .task(id: "\(cle)#\(essai)#\(releve)") { @MainActor in
            let k = "\(cle)#\(essai)#\(releve)"
            guard derniere != k else { return }
            derniere = k
            erreur = nil
            do {
                lecture = try await charger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
                erreur = m
            } catch {
                if Task.isCancelled || error is CancellationError { derniere = nil; return }
                erreur = error.localizedDescription
            }
        }
        // Changement d'enfant / de clé : ne pas afficher les données précédentes.
        .onChange(of: cle) { _, _ in lecture = nil }
    }
}

struct Ligne: View {
    let titre: String
    var detail: String?
    var droite: String?
    var body: some View {
        HStack {
            VStack(alignment: .leading) {
                // Jamais tronqué par « … » : dans une rangée à boutons, la hauteur suit le texte.
                Text(titre).fixedSize(horizontal: false, vertical: true)
                if let d = detail, !d.isEmpty {
                    Text(d).font(Academie.police(.subheadline)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer()
            if let d = droite { Text(d).font(Academie.police(.headline)) }
        }
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Aiguillage des modules

/// Ce que reçoit l'écran d'un module.
struct ContexteEcran {
    let modele: AppModele
    let me: Me
    let espace: Espace
    let ouvrir: (Module) -> Void
}

/// Écran d'un module, déclaré dans le fichier du module et enregistré dans `RegistreEcrans`.
struct EcranDeclare {
    let module: Module
    let contenu: (ContexteEcran) -> AnyView

    init<V: View>(_ module: Module, @ViewBuilder _ contenu: @escaping (ContexteEcran) -> V) {
        self.module = module
        self.contenu = { AnyView(contenu($0)) }
    }
}

struct EcranModule: View {
    let module: Module
    let modele: AppModele
    let me: Me
    let espace: Espace
    let ouvrir: (Module) -> Void

    var body: some View {
        if let e = RegistreEcrans.pour(module) {
            e.contenu(ContexteEcran(modele: modele, me: me, espace: espace, ouvrir: ouvrir))
        }
    }
}

/// Écrans des modules d'origine. Les nouveaux modules déclarent le leur dans leur propre fichier.
let ecransHistoriques: [EcranDeclare] = [
    EcranDeclare(.accueil) { Accueil(modele: $0.modele, me: $0.me, espace: $0.espace, ouvrir: $0.ouvrir) },
    EcranDeclare(.appel) { EcranAppel(modele: $0.modele, observe: $0.espace.observe, punit: $0.espace.punit, incident: $0.espace.incident,
                                      signale: $0.espace.contient(.suiviPersonnel)) },
    EcranDeclare(.vieScolaire) { EcranVieScolaireJour(modele: $0.modele, monId: $0.me.userId) },
    EcranDeclare(.absences) { c in AvecEnfants(modele: c.modele) { EcranAbsences(modele: c.modele, enfant: $0) } },
    EcranDeclare(.notes) { EcranNotes(modele: $0.modele, me: $0.me, espace: $0.espace) },
    EcranDeclare(.agenda) { EcranAgenda(modele: $0.modele, me: $0.me, espace: $0.espace) },
    EcranDeclare(.saisieNotes) { EcranSaisieNotes(modele: $0.modele) },
    EcranDeclare(.edt) { EcranEdt(modele: $0.modele, me: $0.me, espace: $0.espace) },
    EcranDeclare(.messagerie) { EcranMessagerie(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) },
    EcranDeclare(.signaler) { EcranSignaler(modele: $0.modele) },
    EcranDeclare(.materiel) { EcranMateriel(modele: $0.modele) },
    EcranDeclare(.astreinte) { EcranAstreinte(modele: $0.modele) },
    EcranDeclare(.mesCles) { EcranMesCles(modele: $0.modele) },
    EcranDeclare(.monMateriel) { EcranMonMateriel(modele: $0.modele) },
    EcranDeclare(.invitations) { EcranInvitations(modele: $0.modele) },
    EcranDeclare(.partenariats) { EcranPartenariats(modele: $0.modele) },
    EcranDeclare(.formulaires) { EcranFormulaires(modele: $0.modele) },
    EcranDeclare(.autorisations) { EcranAutorisations(modele: $0.modele) },
    EcranDeclare(.aesh) { EcranMesAccompagnes(modele: $0.modele) },
    EcranDeclare(.mesAmenagements) { EcranMesAmenagements(modele: $0.modele, me: $0.me, espace: $0.espace) },
    EcranDeclare(.elevesAmenages) { EcranElevesAmenages(modele: $0.modele) },
    EcranDeclare(.mesConvocations) { EcranMesConvocations(modele: $0.modele) },
    EcranDeclare(.eleves) { EcranEleves(modele: $0.modele) },
    EcranDeclare(.mesClasses) { EcranMesClasses(modele: $0.modele) },
    EcranDeclare(.profil) { EcranProfil(modele: $0.modele, me: $0.me, personnel: $0.espace.profil == .personnel) },
]

// MARK: - Accueil

struct Accueil: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    let ouvrir: (Module) -> Void
    @State private var alertes: [AlerteRecue] = []
    @State private var versionAlertes = 0

    var body: some View {
        List {
            // Une alerte en cours passe avant tout.
            BandeauAlerteEnCours(modele: modele, alertes: alertes) { versionAlertes += 1 }
            SectionAujourdhui(modele: modele)
            Section {
                ForEach(espace.modules.filter { $0 != .accueil && $0 != .profil }.prefix(4)) { m in
                    Button { ouvrir(m) } label: { Label(Portail.traduire(modele.dictionnaire, m.titre), systemImage: m.symbole) }
                }
            }
            if espace.profil == .personnel {
                Chargeur(modele: modele, cle: "anniversaires", charger: { direct(try await modele.client!.ligneAnniversaires()) }) { l, _ in
                    if !l.isEmpty { Text(l) }
                }
            }
            if espace.enseigne {
                Section("Mes cours du jour") {
                    Chargeur(modele: modele, cle: "cours", charger: { try await modele.lecteur!.lire(Chemins.mesCreneaux(aujourdHui()), [EdtCreneau].self) }) { cr, _ in
                        if cr.isEmpty { Text("Aucun cours aujourd'hui.") }
                        ForEach(cr.sorted { $0.heureDebut < $1.heureDebut }) { s in
                            Ligne(titre: "\(s.heureDebut.prefix(5)) · \(s.classe)", detail: s.matiereLibelle, droite: s.salle)
                        }
                    }
                }
            }
            // ANN-199 : la journée de l'enfant ou de l'élève.
            switch espace.profil {
            case .eleve: Section("Aujourd'hui") { JourDe(modele: modele, eleveId: nil) }
            case .famille:
                Section("Aujourd'hui") { AvecEnfants(modele: modele, rubrique: "annonces") { e in JourDe(modele: modele, eleveId: e.id) } }
            case .personnel: EmptyView()
            }
            Section("Annonces") {
                // AN1 : une seule liste pour tous les profils (ce qui est adressé à la personne, anciennes annonces comprises).
                Annonces(modele: modele, cle: "annonces") { try await modele.client!.filAnnonces() }
            }
        }
        .task(id: versionAlertes) { @MainActor in
            await BandeauAlerteEnCours.suivreAlertes(modele) { alertes = $0 }
        }
    }
}

struct JourDe: View {
    let modele: AppModele
    let eleveId: String?
    var body: some View {
        // Une indisponibilité ne masque jamais le reste de l'accueil : la section reste alors vide.
        Chargeur(modele: modele, cle: "jour-\(eleveId ?? "moi")", charger: {
            let v: InformationsDuJour? = try? await modele.client!.informationsDuJour(eleveId)
            return direct(v)
        }) { i, _ in
            ForEach(i?.coursAnnules ?? [], id: \.self) { Text($0) }
            if let menus = i?.menus, !menus.isEmpty { Text("Au menu : " + menus.joined(separator: " · ")) }
        }
    }
}

struct Annonces: View {
    let modele: AppModele
    let cle: String
    let charger: () async throws -> [PublicationFil]
    var body: some View {
        Chargeur(modele: modele, cle: cle, charger: { direct(try await charger()) }) { a, _ in
            if a.isEmpty { Text("Aucune annonce.") }
            ForEach(ScolIACore.Annonces.ordonner(a).prefix(5)) { Ligne(titre: $0.titre ?? "", detail: String(($0.corps ?? "").prefix(140))) }
        }
    }
}

// MARK: - Appel (professeur)

struct EcranAppel: View {
    let modele: AppModele
    let observe: Bool
    var punit = false
    var incident = false
    var signale = false
    @State private var appel: Appel?
    @State private var erreur: String?
    @State private var confirmer = false
    /// AS10 : dernier bilan d'envoi des gestes gardés sur le téléphone.
    @State private var bilan: String?

    /// Retard à préciser, ou ligne d'un appel validé à corriger : la saisie attend dans une feuille.
    @State private var saisieLigne: SaisieLigneAppel?

    private func majLigne(_ eleveId: String, _ etat: String) {
        guard var copie = appel, let i = copie.lignes.firstIndex(where: { $0.eleveId == eleveId }) else { return }
        copie.lignes[i].etat = etat
        appel = copie
    }

    private func noterRetard(_ a: Appel, _ eleveId: String, _ minutes: Int) {
        if AppelHorsLigne.estLocal(a.id) || !modele.journalAppel.enAttente(a.id).isEmpty {
            noterLocalement(a.id, eleveId, .retard, minutes: minutes)
            lancer { try await envoyerLot(a.id, valider: false) }
            return
        }
        lancer {
            do {
                try await modele.cles.executer("marquer:\(a.id):\(eleveId):retard:\(minutes)", famille: "marquer:\(a.id):\(eleveId):") { k in _ = try await modele.client!.pointerRetard(appelId: a.id, eleveId: eleveId, minutes: minutes, cle: k) }
                majLigne(eleveId, EtatAppel.retard.rawValue)
            } catch ErreurApi.horsLigne {
                noterLocalement(a.id, eleveId, .retard, minutes: minutes)
                bilan = AppelHorsLigne.messageCoupure
            }
        }
    }

    private func corriger(_ a: Appel, _ eleveId: String, _ etat: EtatAppel, _ minutes: Int?, _ motif: String, _ texte: String?) {
        lancer {
            guard let ligne = try await modele.client!.appelDetail(a.id).lignes.first(where: { $0.eleveId == eleveId }) else {
                erreur = "Cet élève n'est plus sur la feuille."
                return
            }
            if ligne.etat != a.lignes.first(where: { $0.eleveId == eleveId })?.etat {
                // Corrigée par quelqu'un d'autre depuis l'affichage : on montre, sans écraser.
                majLigne(eleveId, ligne.etat)
                bilan = CorrectionAppel.ligneChangee
                return
            }
            let corps = CorrectionLigneBody(eleveId: eleveId, etat: etat.rawValue, minutes: minutes, motifCode: motif, motifTexte: texte, versionBase: ligne.version)
            majLigne(eleveId, try await modele.client!.corrigerLigne(appelId: a.id, corps).etat)
            bilan = "Correction enregistrée."
        }
    }

    private func noterLocalement(_ appelId: String, _ eleveId: String, _ etat: EtatAppel, minutes: Int? = nil) {
        modele.journalAppel.noter(appelId: appelId, eleveId: eleveId, etat: etat.rawValue, versionBase: nil, minutes: minutes)
        modele.enregistrerJournalAppel()
        guard var copie = appel, let i = copie.lignes.firstIndex(where: { $0.eleveId == eleveId }) else { return }
        copie.lignes[i].etat = etat.rawValue
        appel = copie
    }

    /// Envoie le lot ; sans réseau, les gestes restent au téléphone (rejeu sans doublon côté serveur).
    private func envoyerLot(_ demande: String, valider: Bool) async throws {
        var appelId = demande
        if valider { modele.journalAppel.demanderValidation(appelId) }
        defer { modele.enregistrerJournalAppel() }
        do {
            // Appel préparé hors ligne : il s'ouvre d'abord au serveur, puis ses gestes le suivent.
            if let local = appel, local.id == demande, AppelHorsLigne.estLocal(demande), let creneau = local.creneauId {
                let ouvert = try await modele.cles.executer("ouvrir:\(creneau):\(local.jour)") { k in try await modele.client!.ouvrirAppel(creneauId: creneau, jour: local.jour, cle: k) }
                modele.journalAppel.renommer(demande, ouvert.id)
                appelId = ouvert.id
                appel = avecGestes(ouvert)
            }
            guard let corps = modele.journalAppel.corps(appelId: appelId) else { return }
            let r = try await modele.client!.envoyerLotAppel(appelId, corps)
            bilan = AppelHorsLigne.libelleBilan(modele.journalAppel.appliquerReponse(appelId: appelId, r))
            if r.valide == true, var copie = appel { copie.statut = "clos"; appel = copie }
        } catch ErreurApi.horsLigne {
            bilan = modele.journalAppel.validationDemandee(appelId) ? AppelHorsLigne.messageValidationDifferee : AppelHorsLigne.messageCoupure
        }
    }

    private func avecGestes(_ a: Appel) -> Appel {
        var copie = a
        for o in modele.journalAppel.enAttente(a.id) {
            if let i = copie.lignes.firstIndex(where: { $0.eleveId == o.eleveId }) { copie.lignes[i].etat = o.etat }
        }
        return copie
    }

    /// Ouvre la séance ; sans réseau, sur la liste préparée ce matin.
    private func ouvrirSeance(_ creneauId: String) {
        lancer {
            let j = aujourdHui()
            let local = AppelHorsLigne.idLocal(creneauId, j)
            do {
                let ouvert = try await modele.cles.executer("ouvrir:\(creneauId):\(j)") { k in try await modele.client!.ouvrirAppel(creneauId: creneauId, jour: j, cle: k) }
                modele.journalAppel.renommer(local, ouvert.id)
                modele.enregistrerJournalAppel()
                appel = avecGestes(ouvert)
                if modele.journalAppel.appelsEnAttente().contains(ouvert.id) { try await envoyerLot(ouvert.id, valider: false) }
            } catch ErreurApi.horsLigne {
                let liste = try await modele.lecteur!.lire(AppelHorsLigne.cheminPreparation, [AppelPrepare].self).valeur
                guard let prepare = liste.first(where: { $0.creneauId == creneauId && $0.jour == j }) else { throw ErreurApi.horsLigne }
                appel = AppelHorsLigne.appelLocal(prepare, modele.journalAppel)
                bilan = "Sans réseau : la feuille préparée ce matin. Vos gestes restent sur le téléphone."
            }
        }
    }

    private func lancer(_ bloc: @escaping () async throws -> Void) {
        Task {
            erreur = nil
            do { try await bloc() } catch ErreurApi.nonAuthentifie { modele.sessionPerdue() } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch { erreur = error.localizedDescription }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            // Exclusion non transmise : rappel affiché tant que le professeur n'a pas réessayé ou prévenu la vie scolaire.
            ForEach(modele.exclusionsNonTransmises.sorted(by: { $0.value < $1.value }), id: \.key) { eleveId, nom in
                VStack(alignment: .leading) {
                    Text(ExclusionRepli.banniere(nom)).foregroundStyle(.red)
                    Button(ExclusionRepli.prevenue) { modele.exclusionsNonTransmises[eleveId] = nil }
                }.padding(.horizontal)
            }
            contenu
        }
    }

    @ViewBuilder private var contenu: some View {
        if let a = appel {
            feuille(a)
        } else {
            List {
                if let e = erreur { MessageErreur(texte: e) }
                Chargeur(modele: modele, cle: "seances", charger: { try await modele.lecteur!.lire(Chemins.mesCreneaux(aujourdHui()), [EdtCreneau].self) }) { cr, _ in
                    if cr.isEmpty { Text("Aucune séance aujourd'hui.") }
                    ForEach(cr.sorted { $0.heureDebut < $1.heureDebut }) { s in
                        Button {
                            ouvrirSeance(s.id)
                        } label: {
                            Ligne(titre: "\(s.heureDebut.prefix(5))–\(s.heureFin.prefix(5)) · \(s.classe)", detail: s.matiereLibelle, droite: "Faire l'appel")
                        }
                    }
                }
            }
            // Préparation : les listes du jour sont gardées (chiffrées, jusqu'à minuit) pour le gymnase ou la sortie.
            .task { await modele.preparerAppels() }
        }
    }

    @ViewBuilder
    private func feuille(_ a: Appel) -> some View {
        let absents = a.lignes.filter { $0.etat == "absent" }.count
        let retards = a.lignes.filter { $0.etat == "retard" }.count
        let local = AppelHorsLigne.estLocal(a.id)
        List {
            Section {
                Text("\(a.classe) · \(a.matiereLibelle ?? "")").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                Text("\(a.lignes.count) élèves · \(absents) absent(s) · \(retards) retard(s)\(a.estClos ? " · appel clos" : "")")
                if let e = erreur { MessageErreur(texte: e) }
                ForEach(a.consignes ?? [], id: \.self) { c in Text(c).font(Academie.police(.footnote).bold()).foregroundStyle(.red) }
                let gestes = modele.journalAppel.enAttente(a.id).count
                if modele.journalAppel.validationDemandee(a.id) { Text(AppelHorsLigne.messageValidationDifferee).foregroundStyle(.red) }
                if gestes > 0 || modele.journalAppel.validationDemandee(a.id) {
                    Text(AppelHorsLigne.libelleEnAttente(gestes)).foregroundStyle(.red)
                    Button("Envoyer maintenant") { lancer { try await envoyerLot(a.id, valider: false) } }
                }
                if let b = bilan { Text(b).font(Academie.police(.footnote)) }
                if a.estClos { BoutonIncoherencesAppel(modele: modele, appelId: a.id, noms: Dictionary(a.lignes.map { ($0.eleveId, $0.eleveLabel ?? "Élève") }, uniquingKeysWith: { p, _ in p })) }
            }
            if !a.estClos && !local {
                DicteeAppelVue(modele: modele, appelId: a.id) { m in
                    lancer {
                        try await modele.cles.executer("marquer:\(a.id):\(m.eleveId):\(m.etat):\(m.minutes ?? 0)", famille: "marquer:\(a.id):\(m.eleveId):") { k in
                            if m.etat == "retard", let n = m.minutes {
                                _ = try await modele.client!.pointerRetard(appelId: a.id, eleveId: m.eleveId, minutes: n, cle: k)
                            } else {
                                try await modele.client!.marquer(appelId: a.id, eleveId: m.eleveId, etat: .absent, cle: k)
                            }
                        }
                        majLigne(m.eleveId, m.etat)
                    }
                }
            }
            BoutonUrgenceClasse(modele: modele)
            ForEach(a.lignes) { l in
                VStack(alignment: .leading) {
                    Text(l.eleveLabel ?? "Élève")
                    if let c = l.libelleCourt { Text(c.prefix(1).uppercased() + c.dropFirst()).font(Academie.police(.footnote).bold()).foregroundStyle(.blue) }
                    BoutonAmenagements(modele: modele, eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève")
                    if observe { BoutonObservation(modele: modele, eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève") }
                    if signale { BoutonPreoccupation(modele: modele, eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève") }
                    if (punit || incident) && !local { BoutonSanctions(modele: modele, appelId: a.id, eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève", punit: punit, incident: incident) }
                    if a.estClos { BoutonHistoriqueAppel(modele: modele, appelId: a.id, eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève") }
                    Picker(l.eleveLabel ?? "Élève", selection: Binding<EtatAppel?>(
                        get: { EtatAppel(rawValue: l.etat) },
                        set: { nouvel in
                            guard let e = nouvel else { return }
                            if a.estClos {
                                if l.etat != e.rawValue { saisieLigne = SaisieLigneAppel(eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève", etat: e, correction: true) }
                            } else if e == .retard {
                                saisieLigne = SaisieLigneAppel(eleveId: l.eleveId, nom: l.eleveLabel ?? "l'élève", etat: e, correction: false)
                            } else if local || !modele.journalAppel.enAttente(a.id).isEmpty {
                                // Des gestes attendent déjà : on garde l'ordre de saisie, tout part ensemble.
                                noterLocalement(a.id, l.eleveId, e)
                                lancer { try await envoyerLot(a.id, valider: false) }
                            } else {
                                lancer {
                                    do {
                                        try await modele.cles.executer("marquer:\(a.id):\(l.eleveId):\(e.rawValue)", famille: "marquer:\(a.id):\(l.eleveId):") { k in try await modele.client!.marquer(appelId: a.id, eleveId: l.eleveId, etat: e, cle: k) }
                                        guard var copie = appel else { return }
                                        if let i = copie.lignes.firstIndex(where: { $0.eleveId == l.eleveId }) { copie.lignes[i].etat = e.rawValue }
                                        appel = copie
                                    } catch ErreurApi.horsLigne {
                                        noterLocalement(a.id, l.eleveId, e)
                                        bilan = AppelHorsLigne.messageCoupure
                                    }
                                }
                            }
                        })) {
                        ForEach(EtatAppel.allCases, id: \.self) { Text($0.libelle).tag(Optional($0)) }
                    }
                    .pickerStyle(.segmented)
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Retour") { appel = nil } }
            if !a.estClos { ToolbarItem(placement: .confirmationAction) { Button("Valider") { confirmer = true } } }
        }
        .sheet(item: $saisieLigne) { s in
            FeuilleLigneAppel(saisie: s) { minutes, motif, texte in
                saisieLigne = nil
                if s.correction { corriger(a, s.eleveId, s.etat, minutes, motif, texte) } else if let m = minutes { noterRetard(a, s.eleveId, m) }
            } annuler: { saisieLigne = nil }
        }
        // Action sensible : confirmation explicite.
        .confirmationDialog("Valider l'appel ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button(a.coursAVenir == nil ? "Valider l'appel" : "Valider quand même") {
                lancer {
                    // Des gestes attendent : l'appel est validé dans le même lot, après eux (AS10).
                    if local || !modele.journalAppel.enAttente(a.id).isEmpty { try await envoyerLot(a.id, valider: true) }
                    else {
                        do {
                            appel = try await modele.cles.executer("clore:\(a.id)") { k in try await modele.client!.clore(appelId: a.id, cle: k) }
                        } catch ErreurApi.horsLigne {
                            modele.journalAppel.demanderValidation(a.id)
                            modele.enregistrerJournalAppel()
                            bilan = AppelHorsLigne.messageValidationDifferee
                        }
                    }
                }
            }
        } message: {
            Text("\(absents) absent(s), \(retards) retard(s). Les familles seront prévenues. Vous pourrez encore corriger une ligne aujourd'hui, avec un motif."
                 + (a.coursAVenir.map { "\n\nCe cours n'a pas commencé (\($0)) : les familles des absents seraient prévenues avant même le début." } ?? ""))
        }
    }
}

/// Ce que la feuille de saisie doit demander pour une ligne.
struct SaisieLigneAppel: Identifiable {
    let eleveId: String
    let nom: String
    let etat: EtatAppel
    let correction: Bool
    var id: String { eleveId }
}

struct FeuilleLigneAppel: View {
    let saisie: SaisieLigneAppel
    let valider: (Int?, String, String?) -> Void
    let annuler: () -> Void
    @State private var minutes = ""
    @State private var motif = CorrectionAppel.motifs[0].code
    @State private var texte = ""

    private var retard: Bool { saisie.etat == .retard }

    var body: some View {
        NavigationStack {
            Form {
                if retard { TextField("Minutes de retard", text: $minutes).keyboardType(.numberPad) }
                if saisie.correction {
                    Picker("Motif", selection: $motif) {
                        ForEach(CorrectionAppel.motifs, id: \.code) { Text($0.libelle).tag($0.code) }
                    }
                    TextField("Précision (facultatif)", text: $texte)
                }
            }
            .navigationTitle(saisie.correction ? "Corriger : \(saisie.nom)" : "Retard de \(saisie.nom)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler", action: annuler) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(saisie.correction ? "Corriger" : "Noter le retard") {
                        let precision = String(texte.trimmingCharacters(in: .whitespacesAndNewlines).prefix(200))
                        valider(retard ? CorrectionAppel.minutes(minutes) : nil, motif, precision.isEmpty ? nil : precision)
                    }
                    .disabled(retard && CorrectionAppel.minutes(minutes) == nil)
                }
            }
        }
    }
}

// MARK: - Famille

struct AvecEnfants<Contenu: View>: View {
    let modele: AppModele
    /// Rubrique de l'espace famille que l'écran montre ; fermée pour l'enfant choisi, l'écran le dit au lieu d'appeler le serveur.
    var rubrique: String? = nil
    @ViewBuilder let contenu: (EnfantFamille) -> Contenu
    @State private var choisi: String?

    var body: some View {
        Chargeur(modele: modele, cle: "enfants", charger: { try await modele.lecteur!.lire(Chemins.enfants, [EnfantFamille].self) }) { enfants, _ in
            if let premier = enfants.first {
                let e = enfants.first { $0.id == choisi } ?? premier
                VStack {
                    if enfants.count > 1 {
                        Picker("Enfant", selection: Binding(get: { e.id }, set: { choisi = $0 })) {
                            ForEach(enfants) { Text($0.prenom).tag($0.id) }
                        }
                        .pickerStyle(.segmented)
                        .padding(.horizontal)
                    }
                    if rubrique.map({ e.ouvre($0) }) ?? true {
                        contenu(e).id(e.id)
                    } else {
                        Text("Cette rubrique n'est pas ouverte sur votre compte pour \(e.prenom). L'établissement peut vous renseigner.")
                    }
                }
            } else {
                Text("Aucun enfant rattaché à votre compte dans cet établissement.")
            }
        }
    }
}

struct EcranAbsences: View {
    let modele: AppModele
    let enfant: EnfantFamille
    @State private var aJustifier: Absence?
    @State private var motif = ""
    @State private var erreur: String?
    @State private var envoi = false
    @State private var rechargement = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "\(enfant.id)#\(rechargement)", charger: { direct(try await modele.client!.resumeEnfant(enfant.id)) }) { r, _ in
                if enfant.peutJustifierAbsence {
                    ActionsAbsencesFamille(modele: modele, enfant: enfant, recharger: { rechargement += 1 })
                }
                Section("Absences à justifier") {
                    if r.absencesAJustifier.isEmpty { Text("Aucune absence à justifier pour \(enfant.prenom).") }
                    ForEach(r.absencesAJustifier) { a in
                        Button { if enfant.peutJustifierAbsence { aJustifier = a; motif = "" } } label: {
                            Ligne(titre: a.debut == a.fin ? "Le \(dateFr(a.debut))" : "Du \(dateFr(a.debut)) au \(dateFr(a.fin))",
                                  detail: a.motif, droite: enfant.peutJustifierAbsence ? "Justifier" : nil)
                        }
                    }
                    if !enfant.peutJustifierAbsence { Text("Votre compte n'a pas le droit de justifier les absences de cet enfant.").font(Academie.police(.footnote)) }
                }
                if !r.carnetASigner.isEmpty {
                    Section("Carnet à signer") {
                        ForEach(r.carnetASigner) { c in
                            Ligne(titre: c.titre, detail: dateFr(c.dateEntree))
                            if let t = c.corps, !t.isEmpty { Text(t).font(Academie.police(.callout)) }
                            SignerCarnet(modele: modele, entreeId: c.id, titre: c.titre, recharger: { rechargement += 1 })
                        }
                    }
                }
                if let e = erreur { MessageErreur(texte: e) }
            }
        }
        .sheet(item: $aJustifier) { a in
                    NavigationStack {
                        Form {
                            TextField("Motif", text: $motif, axis: .vertical).lineLimit(2...6)
                        }
                        .navigationTitle("Absence du \(dateFr(a.debut))")
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) { Button("Annuler") { aJustifier = nil } }
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Envoyer") {
                                    envoi = true
                                    Task { @MainActor in
                                        defer { envoi = false }
                                        do {
                                            let texte = String(motif.prefix(500))
                                            _ = try await modele.cles.executer("justifier:\(a.id):\(texte)", famille: "justifier:\(a.id):") { k in try await modele.client!.justifierAbsence(a.id, motif: texte, cle: k) }
                                            aJustifier = nil
                                            rechargement += 1
                                        } catch ErreurApi.nonAuthentifie {
                                            modele.sessionPerdue()
                                        } catch {
                                            erreur = error.localizedDescription
                                            aJustifier = nil
                                        }
                                    }
                                }
                                .disabled(motif.trimmingCharacters(in: .whitespaces).isEmpty || envoi)
                            }
                        }
                    }
        }
    }
}

// MARK: - Notes

struct ListeNotes: View {
    let modele: AppModele
    let eleveId: String
    var body: some View {
        List {
            Chargeur(modele: modele, cle: eleveId, charger: { try await modele.lecteur!.lire(Chemins.notes(eleveId), [Note].self) }) { notes, _ in
                if notes.isEmpty { Text("Aucune note pour le moment.") }
                ForEach(notes.sorted { $0.dateNote > $1.dateNote }) { n in
                    Ligne(titre: n.matiereLibelle ?? "Matière", detail: [n.libelle, dateFr(n.dateNote)].compactMap { $0 }.joined(separator: " · "),
                          droite: "\(formatNote(n.valeur))/\(formatNote(n.sur))")
                }
            }
        }
    }
}

struct EcranNotes: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    var body: some View {
        switch espace.profil {
        case .eleve:
            if let id = me.eleveId { ListeNotes(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
        case .famille:
            AvecEnfants(modele: modele) { e in
                if e.peutVoirNotes { ListeNotes(modele: modele, eleveId: e.id) } else { Text("Votre compte n'a pas accès aux notes de cet enfant.") }
            }
        default:
            Text("Consultez les notes d'un élève depuis le web.")
        }
    }
}

// MARK: - Cahier de textes, EDT

struct ListeCahier: View {
    let modele: AppModele
    let chemin: String
    var classe: String? = nil
    var body: some View {
        List {
            Chargeur(modele: modele, cle: chemin, charger: { try await modele.lecteur!.lire(chemin, [SeanceCahier].self) }) { liste, _ in
                SeancesSaisies(liste: liste, classe: classe)
            }
        }
    }
}

struct SeancesSaisies: View {
    let liste: [SeanceCahier]
    var classe: String? = nil
    var body: some View {
        let saisies = liste.filter { (classe == nil || $0.classe == classe) && $0.contenu != nil }
            .sorted { ($0.jour + $0.heureDebut) > ($1.jour + $1.heureDebut) }
        if saisies.isEmpty { Text("Aucune séance renseignée ces deux dernières semaines.") }
        ForEach(saisies) { s in
            Ligne(titre: "\(s.matiereLibelle) · \(dateFr(s.jour))", detail: [s.contenu?.contenu, s.contenu?.ressources].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "\n"))
        }
    }
}

struct EcranAgenda: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    var body: some View {
        switch espace.profil {
        // Travaux à faire (socle 20) : l'élève les coche, la famille les lit ; puis le cahier de textes de la classe.
        case .eleve: CahierDeLEnfant(modele: modele, eleveId: nil, peutCocher: true)
        case .famille: AvecEnfants(modele: modele, rubrique: "cahier") { CahierDeLEnfant(modele: modele, eleveId: $0.id, peutCocher: false) }
        default: AgendaPersonnel(modele: modele)
        }
    }
}

/// Personnel : cahier de textes d'une des classes de ses séances du jour (le serveur borne au périmètre).
struct AgendaPersonnel: View {
    let modele: AppModele
    @State private var choisie: String?

    var body: some View {
        Chargeur(modele: modele, cle: "agenda-classes", charger: { try await modele.lecteur!.lire(Chemins.mesCreneaux(aujourdHui()), [EdtCreneau].self) }) { cr, _ in
            let classes = Array(Set(cr.map(\.classe))).sorted()
            if let premiere = classes.first {
                let classe = choisie.flatMap { classes.contains($0) ? $0 : nil } ?? premiere
                VStack {
                    if classes.count > 1 {
                        Picker("Classe", selection: Binding(get: { classe }, set: { choisie = $0 })) {
                            ForEach(classes, id: \.self) { Text($0).tag($0) }
                        }
                        .pickerStyle(.segmented)
                        .padding(.horizontal)
                    }
                    ListeCahier(modele: modele, chemin: Chemins.cahierSeances(jour: aujourdHui()), classe: classe).id(classe)
                }
            } else {
                Text("Aucune classe dans vos séances du jour. Le cahier de textes complet est sur le web.")
            }
        }
    }
}

struct EcranEdt: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    var body: some View {
        switch espace.profil {
        case .eleve:
            if let id = me.eleveId { MaSemaine(modele: modele, moi: me.userId, eleveId: id) }
        case .famille:
            AvecEnfants(modele: modele, rubrique: "emploi_du_temps") { MaSemaine(modele: modele, moi: me.userId, eleveId: $0.id).id($0.id) }
        default:
            MaSemaine(modele: modele, moi: me.userId)
        }
    }
}

// MARK: - Messagerie

struct EcranMessagerie: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?
    @State private var envoye: String?
    @State private var rechargement = 0
    @State private var releve = 0
    @State private var charte: CharteMessagerie?
    var body: some View {
        List {
            SectionCharte(modele: modele, charte: $charte)
            SectionRestriction(modele: modele)
            if let m = envoye { Text(m) }
            if MessagerieFamille.peutEcrire(profil) {
                NavigationLink("Nouveau message") {
                    EcranNouveauMessage(modele: modele, profil: profil, eleveId: eleveId) { envoye = $0; rechargement += 1 }
                }
            }
            if profil != .personnel {
                NavigationLink("Mots à signer") { EcranMotsASigner(modele: modele, profil: profil, eleveId: eleveId) }
            }
            Chargeur(modele: modele, cle: "fils#\(rechargement)", releve: releve, charger: { try await modele.lecteur!.lire(Chemins.fils, [MsgFil].self) }) { fils, _ in
                if fils.isEmpty { Text("Aucun message.") }
                ForEach(fils.sorted { $0.lastMessageAt > $1.lastMessageAt }) { f in
                    NavigationLink(value: f.id) {
                        Ligne(titre: f.sujet, detail: [f.eleveLabel, dateFr(f.lastMessageAt)].compactMap { $0 }.joined(separator: " · "),
                              droite: f.nbNonLus > 0 ? "\(f.nbNonLus) non lu(s)" : nil)
                    }
                }
            }
            if !MessagerieFamille.peutEcrire(profil) {
                Text("Pour écrire à une famille, utilisez « Écrire à une famille » ou le web.").font(Academie.police(.footnote))
            }
        }
        .navigationDestination(for: String.self) { EcranFil(modele: modele, filId: $0) }
        .modifier(SuivreFluxMessages(modele: modele, filId: nil, releve: $releve))
        .task { @MainActor in charte = try? await modele.client!.charteMessagerie() }
    }
}

struct EcranFil: View {
    let modele: AppModele
    let filId: String
    @State private var reponse = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var rechargement = 0
    @State private var erreur: String?
    /// Traductions demandées depuis cet écran : elles priment sur celles lues avec le fil.
    @State private var traductions: [String: Traduction] = [:]
    @State private var demandes: Set<String> = []
    @State private var demandees: Set<String> = []

    @State private var contexte: ContexteFil?
    @State private var releve = 0
    @State private var cartes: [CarteDocument] = []

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "\(filId)#\(rechargement)", releve: releve, charger: { direct(try await modele.client!.fil(filId)) }) { d, _ in
                if let absents = contexte?.absents, !absents.isEmpty {
                    Section { ForEach(absents, id: \.nom) { a in Text(a.phrase).font(.footnote) } }
                }
                Section(d.fil.sujet) {
                    ForEach(d.messages) { m in
                        VStack(alignment: .leading, spacing: 4) {
                            Text("\(m.auteurLabel ?? "—") · \(dateFr(m.createdAt))").font(Academie.police(.caption))
                            CorpsTraduit(corps: m.corps, traduction: traductions[m.id] ?? m.traduction, enDemande: demandes.contains(m.id),
                                         traduire: { traduire(m.id) }, signaler: { signaler(m.id) })
                            if let moi = modele.monUserId, MessagerieGestes.peutGerer(auteurUserId: m.auteurUserId, corps: m.corps, moi: moi) {
                                GestesMessageMobile(modele: modele, messageId: m.id, corps: m.corps) { rechargement += 1 }
                            }
                            if let moi = modele.monUserId, m.auteurUserId != moi {
                                SignalerMessageMobile(modele: modele, filId: filId, messageId: m.id) { rechargement += 1 }
                            }
                            ForEach(contexte?.cartes.filter { $0.messageId == m.id } ?? [], id: \.nature) { c in
                                if let l = c.libelle { Label("À faire : \(l)", systemImage: "arrow.forward.circle").font(.footnote) }
                            }
                            ForEach(cartes.filter { $0.messageId == m.id }) { c in
                                if c.lisible {
                                    NavigationLink("Ouvrir \(c.titre ?? "le document")") { DocumentJoint(modele: modele, carte: c) }
                                } else {
                                    Text("Document non disponible").font(.footnote)
                                }
                            }
                            ForEach(m.pieces) { p in
                                NavigationLink("Ouvrir \(PiecesMessage.libelle(p))") { VisionneusePiece(modele: modele, piece: p) }
                            }
                        }
                    }
                }
                // Raccourcis joints et réponse d'absence : un échec laisse la conversation lisible.
                .task(id: d.messages.map(\.id)) {
                    contexte = try? await modele.client!.contexteConversation(filId)
                }
                .task(id: d.messages.map(\.id)) {
                    cartes = (try? await modele.client!.cartesDocument(filId)) ?? []
                }
                // Traductions d'office, une seule fois par message.
                .task(id: d.messages.map(\.id)) {
                    for id in Traductions.aDemander(d.messages, deja: demandees) { traduire(id) }
                }
                SectionSuiviConversation(modele: modele, filId: filId, nbMessages: d.messages.count) { rechargement += 1 }
                SectionGestesConversation(modele: modele, filId: filId) { rechargement += 1 }
                if d.peutRepondre == false {
                    Section { Text(MessagerieGestes.filFerme) }
                } else {
                    Section("Répondre") {
                        if let l = d.langueFamille { Text("Cette famille lit en \(Traductions.nom(l)) : faites des phrases courtes.").font(Academie.police(.footnote)) }
                        TextField("Votre réponse", text: $reponse, axis: .vertical).lineLimit(2...8)
                        BoutonDictee(saisie: $reponse, max: 5000)
                        if let e = erreur { MessageErreur(texte: e) }
                        Button("Envoyer") { confirmer = true }
                            .disabled(reponse.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
                    }
                }
            }
        }
        // Envoi de message : confirmation humaine (posée sur la liste, pas sur une section).
        .confirmationDialog("Envoyer ce message ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") {
                envoi = true
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        let texte = String(reponse.prefix(5000)).trimmingCharacters(in: .whitespacesAndNewlines)
                        _ = try await modele.cles.executer("repondre:\(filId):\(texte)") { k in try await modele.client!.repondre(filId: filId, corps: texte, cle: k) }
                        reponse = ""
                        rechargement += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            Text(String(reponse.prefix(300)))
        }
        .navigationTitle("Message")
        .modifier(SuivreFluxMessages(modele: modele, filId: filId, releve: $releve))
        .onAppear { if reponse.isEmpty { reponse = modele.brouillonMessage(filId) } }
        .onChange(of: reponse) { _, v in modele.garderBrouillonMessage(filId, v) }
    }

    private func traduire(_ id: String) {
        demandees.insert(id)
        demandes.insert(id)
        Task { @MainActor in
            defer { demandes.remove(id) }
            do {
                traductions[id] = try await modele.client!.traduireMessage(filId: filId, messageId: id)
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func signaler(_ id: String) {
        Task { @MainActor in
            do {
                try await modele.client!.signalerTraduction(filId: filId, messageId: id)
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Corps d'un message : la traduction d'abord, l'original à un toucher et jamais perdu.
private struct CorpsTraduit: View {
    let corps: String
    let traduction: Traduction?
    let enDemande: Bool
    let traduire: () -> Void
    let signaler: () -> Void
    @State private var original = false
    @State private var signalee = false

    var body: some View {
        if let t = traduction, t.etat != "inutile" {
            let l = Traductions.libelles(t.langue)
            if t.etat == "traduite", let texte = t.texte {
                if original { Text(corps) } else { dansSaLangue(texte, t.langue) }
                dansSaLangue(Traductions.mention(t.langue), t.langue).font(Academie.police(.footnote))
                // Deux boutons sur une ligne de liste : sans ce style, un toucher les déclencherait tous.
                Button(original ? l.voirTraduction : l.voirOriginal) { original.toggle() }.buttonStyle(.borderless)
                Button(l.signaler) { signalee = true; signaler() }.buttonStyle(.borderless).disabled(signalee)
            } else if t.etat == "refusee" {
                Text(corps)
                dansSaLangue(Traductions.phraseNonTraduit(t), t.langue).font(Academie.police(.footnote))
            } else {
                Text(corps)
                if enDemande || t.etat == "en_cours" {
                    Text(l.enCours).font(Academie.police(.footnote))
                } else {
                    Button(l.traduire, action: traduire).buttonStyle(.borderless)
                }
            }
        } else {
            Text(corps)
        }
    }

    /// Texte dans la langue du lecteur, aligné et orienté comme elle.
    private func dansSaLangue(_ texte: String, _ langue: String) -> some View {
        Text(texte)
            .frame(maxWidth: .infinity, alignment: .leading)
            .environment(\.layoutDirection, Traductions.droiteAGauche(langue) ? .rightToLeft : .leftToRight)
    }
}

// MARK: - Mon compte

struct EcranProfil: View {
    let modele: AppModele
    let me: Me
    /// Profil du personnel : « Mon espace RH » (socle 49, RH-S1) n'est proposé qu'à lui.
    var personnel = false
    @State private var erreur: String?
    @State private var aRevoquer: SessionAppareil?
    @State private var rechargement = 0
    @State private var motDePasse = ""

    var body: some View {
        List {
            Section {
                Ligne(titre: me.email, detail: "\(modele.actif?.nom ?? "") · rôle : \(me.role)")
                Ligne(titre: "Passkeys : \(me.passkeyCount)",
                      detail: me.passkeyCount == 0 ? "Ajoutez une passkey : elle sera bientôt obligatoire." : "Connexion sans mot de passe active.")
                if me.passkeyCount == 0 {
                    // M3 (MB1) : la passkey se crée ici aussi, sans attendre qu'elle soit exigée.
                    SecureField("Mot de passe actuel", text: $motDePasse)
                        .textContentType(.password)
                    Button("Ajouter une passkey") {
                        modele.enroler(motDePasse)
                        motDePasse = ""
                    }
                    .disabled(motDePasse.isEmpty || modele.occupe)
                    if let e = modele.erreur { MessageErreur(texte: e) }
                }
            }
            SectionCasquettes(modele: modele) // socle 6, P12 (Casquettes.swift)
            // Transverse individu (MesAutresComptes.swift) : demandes reçues, déclarer un autre compte.
            Section { NavigationLink("Mes autres comptes") { EcranMesAutresComptes(modele: modele, monEmail: me.email) } }
            if personnel {
                Section {
                    NavigationLink("Mon espace RH") { EcranMonEspaceRh(modele: modele) }
                    NavigationLink("Mes bulletins") { EcranMesBulletins(modele: modele) }
                    NavigationLink("Mes variables de paie") { EcranMesVariablesPaie(modele: modele) }
                }
            }
            Section("Appareils connectés") {
                Chargeur(modele: modele, cle: "sessions#\(rechargement)", charger: { direct(try await modele.client!.sessions()) }) { sessions, _ in
                    ForEach(sessions) { s in
                        HStack {
                            // Libellé issu du User-Agent : texte brut uniquement (E8).
                            Ligne(titre: String((s.appareil ?? "Appareil inconnu").prefix(60)) + (s.courante ? " (cet appareil)" : ""),
                                  detail: "\(s.client == "mobile" ? "Appli" : "Web") · vu le \(dateFr(s.lastSeenAt))")
                            if !s.courante {
                                Button("Déconnecter", role: .destructive) { aRevoquer = s }
                                    .buttonStyle(.borderless) // seul le bouton est actif, pas toute la ligne
                            }
                        }
                    }
                }
                if let e = erreur { MessageErreur(texte: e) }
            }
            SectionSurCeTelephone(modele: modele) // MB7 (SurCeTelephone.swift)
            if modele.rattachements.count > 1 {
                Section("Changer d'établissement") {
                    ForEach(modele.rattachements.filter { $0.id != modele.actif?.id }) { r in Button(r.nom ?? r.slug) { modele.choisir(r) } }
                }
            }
            Section {
                Toggle("Appareil partagé entre plusieurs agents", isOn: Binding(get: { modele.postePartage }, set: { modele.reglerPostePartage($0) }))
                Button(modele.postePartage ? "Changer d'agent" : "Se déconnecter", role: .destructive) { modele.deconnexion() }
            }
        }
        .confirmationDialog("Déconnecter cet appareil ?", isPresented: Binding(get: { aRevoquer != nil }, set: { if !$0 { aRevoquer = nil } }),
                            titleVisibility: .visible, presenting: aRevoquer) { s in
            Button("Déconnecter", role: .destructive) {
                Task { @MainActor in
                    do {
                        try await modele.client!.revoquerSession(s.id)
                        rechargement += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        }
    }
}
#endif
