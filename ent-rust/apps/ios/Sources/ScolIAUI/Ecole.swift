#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « École » (une ligne dans `RegistreEcrans`).
let ecranEcole = EcranDeclare(.ecole) { EcranEcole(modele: $0.modele, moi: $0.me.userId, peutRouvrir: Ecole.peutRouvrirAppel(role: $0.me.role)) }

/// Exécute une action du serveur avec le traitement commun des erreurs ; rend `nil` en cas d'échec (le message est posé
/// dans `erreur`). Le serveur reste seul juge : un refus de droit (403) est dit tel quel.
@MainActor
private func garde<T>(_ modele: AppModele, _ erreur: Binding<String?>, _ bloc: () async throws -> T) async -> T? {
    erreur.wrappedValue = nil
    do {
        return try await bloc()
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch is CancellationError {
    } catch ErreurApi.horsLigne {
        erreur.wrappedValue = Ecole.messageCoupure
    } catch {
        erreur.wrappedValue = error.localizedDescription
    }
    return nil
}

/// Premier degré (socle 50, E50-8), miroir de `Ecole.kt` : on choisit sa classe, puis l'appel de la demi-journée, le cahier
/// journal, le livret ou l'équipe. Profil d'école, ONDE, liste communale et affectation de l'équipe restent sur le web.
struct EcranEcole: View {
    let modele: AppModele
    let moi: String?
    let peutRouvrir: Bool
    private let aujourdhui = AbsencesPersonnel.aujourdhui()
    @State private var classeId: String?
    @State private var section = "appel"

    private let sections = [("tableau", "Tableau"), ("appel", "Appel"), ("cahier", "Cahier"), ("livret", "Livret"), ("equipe", "Équipe"), ("mot", "Mot"), ("photos", "Photos")]

    var body: some View {
        Chargeur(modele: modele, cle: "ecole-classes", charger: {
            direct(try await modele.client!.mesClassesEcole(aujourdhui))
        }) { toutes, _ in
            let classes = Ecole.classesAffichees(toutes)
            if classes.isEmpty {
                Text("Aucune classe : l'appel, le cahier journal et le livret s'ouvrent sur vos classes.").padding()
            } else {
                let classe = classes.first { $0.id == classeId } ?? classes[0]
                VStack(spacing: 0) {
                    VStack(spacing: 8) {
                        if classes.count > 1 {
                            Picker("Classe", selection: Binding(get: { classe.id }, set: { classeId = $0 })) {
                                ForEach(classes) { Text(Ecole.titreClasse($0)).tag($0.id) }
                            }
                            .pickerStyle(.menu)
                        } else {
                            Text(Ecole.titreClasse(classe)).font(Academie.police(.headline))
                        }
                        Picker("Section", selection: $section) {
                            ForEach(sections, id: \.0) { Text($0.1).tag($0.0) }
                        }
                        .pickerStyle(.segmented)
                    }
                    .padding()
                    switch section {
                    case "tableau": SectionTableauEcole(modele: modele, jour: aujourdhui)
                    case "appel": SectionAppelEcole(modele: modele, peutRouvrir: peutRouvrir, classe: classe, jour: aujourdhui).id("appel-\(classe.id)")
                    case "cahier": SectionCahierEcole(modele: modele, classe: classe, aujourdhui: aujourdhui).id("cahier-\(classe.id)")
                    case "livret": SectionLivretEcole(modele: modele, classe: classe, jour: aujourdhui).id("livret-\(classe.id)")
                    case "mot": SectionMotFamillesEcole(modele: modele, classe: classe, jour: aujourdhui).id("mot-\(classe.id)")
                    case "photos": SectionPhotosEcole(modele: modele, classe: classe).id("photos-\(classe.id)")
                    default: SectionEquipeEcole(modele: modele, classe: classe, jour: aujourdhui, moi: moi)
                    }
                }
            }
        }
        .navigationTitle("École")
    }
}

// MARK: - Tableau de l'école

private struct SectionTableauEcole: View {
    let modele: AppModele
    let jour: String

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "ecole-tableau:\(jour)", charger: {
                direct(try await modele.client!.tableauEcoles(jour))
            }) { tableau, _ in
                if tableau.ecoles.isEmpty { Text("Aucune école n'est déclarée.") }
                ForEach(tableau.ecoles) { e in
                    Section(e.nom) {
                        Text(e.sansClasse ?? Ecole.resumeRetards(e.classes))
                        ForEach(e.classes) { c in
                            Ligne(titre: "\(c.libelle) (\(c.effectif))",
                                  detail: "Matin : \(Ecole.libelleEtatAppel(c.matin)) · Après-midi : \(Ecole.libelleEtatAppel(c.apresMidi))")
                        }
                        ForEach(e.alertes) { a in
                            Ligne(titre: "\(a.prenom) \(a.nom) (\(a.classe))",
                                  detail: "\(a.demiJournees) demi-journées sans motif légitime (seuil \(e.seuil))")
                        }
                    }
                }
            }
        }
    }
}

// MARK: - Appel

private struct SectionAppelEcole: View {
    let modele: AppModele
    let peutRouvrir: Bool
    let classe: ClasseEcole
    let jour: String
    @State private var demi = Ecole.demiJourneeParDefaut(heure: Calendar.current.component(.hour, from: Date()))
    @State private var appel: AppelEcole?
    @State private var detail: ClasseDetailEcole?
    @State private var saisies: [String: SaisieAppel] = [:]
    @State private var erreur: String?
    @State private var message: String?
    @State private var envoi = false
    @State private var confirmerCloture = false
    @State private var reouvrir = false
    @State private var essai = 0

    private var eleves: [EleveClasseEcole] { detail?.eleves ?? [] }

    private func statutBinding(_ id: String) -> Binding<String> {
        Binding(get: { saisies[id]?.statut ?? "" }, set: { saisies[id, default: SaisieAppel()].statut = $0; message = nil })
    }

    private func motifBinding(_ id: String) -> Binding<String> {
        Binding(get: { saisies[id]?.motif ?? "inconnu" }, set: { saisies[id, default: SaisieAppel()].motif = $0 })
    }

    private func heureBinding(_ id: String) -> Binding<String> {
        Binding(get: { saisies[id]?.heure ?? "" }, set: { saisies[id, default: SaisieAppel()].heure = String($0.prefix(6)) })
    }

    private func charger() async {
        appel = nil
        let cle = "ecole-ouvrir:\(classe.id):\(jour):\(demi)"
        let r: AppelEcole? = await garde(modele, $erreur) {
            let ouvert = try await modele.cles.executer(cle) { (k: String) async throws -> AppelEcole in
                try await modele.client!.ouvrirAppelEcole(classeId: classe.id, jour: jour, demiJournee: demi, cle: k)
            }
            if detail == nil { detail = try await modele.client!.classeEcole(classe.id, jour: jour) }
            return ouvert
        }
        if let a = r { appel = a; saisies = Ecole.saisiesDepuis(a) }
    }

    /// Enregistre les lignes puis, si besoin, enchaîne (clôture) ; `succes` s'affiche si tout est passé.
    private func enregistrer(_ a: AppelEcole, succes: String, cloturer: Bool) {
        if let refus = Ecole.erreurSaisie(saisies, eleves) { erreur = refus; return }
        envoi = true
        let lignes = Ecole.lignesAEnvoyer(saisies)
        Task { @MainActor in
            defer { envoi = false }
            let r: AppelEcole? = await garde(modele, $erreur) {
                let enregistre = try await modele.cles.executer("ecole-saisir:\(a.id):\("\(lignes)".hashValue)") { (k: String) async throws -> AppelEcole in
                    try await modele.client!.saisirAppelEcole(a.id, lignes: lignes, cle: k)
                }
                guard cloturer else { return enregistre }
                return try await modele.cles.executer("ecole-cloturer:\(enregistre.id)") { (k: String) async throws -> AppelEcole in
                    try await modele.client!.cloturerAppelEcole(enregistre.id, cle: k)
                }
            }
            if let r { appel = r; saisies = Ecole.saisiesDepuis(r); message = succes }
        }
    }

    private func rouvrir(_ a: AppelEcole, motif: String) {
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            let r: AppelEcole? = await garde(modele, $erreur) {
                try await modele.cles.executer("ecole-rouvrir:\(a.id):\(motif)") { (k: String) async throws -> AppelEcole in
                    try await modele.client!.rouvrirAppelEcole(a.id, motif: motif, cle: k)
                }
            }
            if let r { appel = r; saisies = Ecole.saisiesDepuis(r); message = "Appel rouvert." }
        }
    }

    var body: some View {
        Form {
            Section {
                Picker("Demi-journée", selection: $demi) {
                    ForEach(Ecole.demiJournees, id: \.self) { Text(Ecole.libelleDemiJournee($0)).tag($0) }
                }
                .pickerStyle(.segmented)
                .disabled(envoi)
                .onChange(of: demi) { _, _ in message = nil }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if let a = appel {
                let attendus = a.attendusListe
                Section {
                    Text(Ecole.resume(attendus, saisies)).font(Academie.police(.headline)).accessibilityIdentifier("ecole-resume")
                    if let m = message { Text(m) }
                    if a.estCloture {
                        Text("Appel clôturé.").font(Academie.police(.subheadline))
                    } else {
                        Button("Tous présents") { saisies = Ecole.toutPresent(attendus, saisies); message = nil }
                            .disabled(envoi)
                    }
                }
                Section("Élèves") {
                    ForEach(Ecole.elevesTries(eleves, attendus: attendus)) { e in
                        VStack(alignment: .leading, spacing: 6) {
                            Text("\(e.prenom) \(e.nom)").font(Academie.police(.body))
                            Picker("Statut de \(e.prenom)", selection: statutBinding(e.id)) {
                                Text("Présent").tag("present")
                                Text("Absent").tag("absent")
                                Text("En retard").tag("retard")
                            }
                            .pickerStyle(.segmented)
                            .disabled(envoi || a.estCloture)
                            if saisies[e.id]?.statut == "absent" {
                                Picker("Motif", selection: motifBinding(e.id)) {
                                    ForEach(Ecole.motifs, id: \.self) { Text(Ecole.libelleMotif($0)).tag($0) }
                                }
                                .disabled(envoi || a.estCloture)
                            }
                            if saisies[e.id]?.statut == "retard" {
                                TextField("Heure d'arrivée (ex. 08:40)", text: heureBinding(e.id))
                                    .keyboardType(.numbersAndPunctuation)
                                    .disabled(envoi || a.estCloture)
                                if let s = saisies[e.id], let err = Ecole.erreurHeure(s), !s.heure.isEmpty {
                                    Text(err).font(Academie.police(.footnote)).foregroundStyle(.red)
                                }
                            }
                        }
                    }
                }
                Section {
                    if a.estCloture {
                        if peutRouvrir {
                            Button("Rouvrir pour corriger") { reouvrir = true }.disabled(envoi)
                        } else {
                            Text("Une correction se demande à la direction de l'école.")
                        }
                    } else {
                        Button("Enregistrer") { enregistrer(a, succes: "Appel enregistré.", cloturer: false) }
                            .disabled(envoi || saisies.isEmpty)
                        Button("Appel fait") {
                            let reste = Ecole.sansStatut(attendus, saisies)
                            if !reste.isEmpty { erreur = "Il reste \(reste.count) élève(s) à pointer avant de clôturer." }
                            else if let refus = Ecole.erreurSaisie(saisies, eleves) { erreur = refus }
                            else { erreur = nil; confirmerCloture = true }
                        }
                        .disabled(envoi)
                    }
                }
            } else if erreur != nil {
                Section { Button("Réessayer") { essai += 1 } }
            } else {
                Section { ProgressView("Ouverture de l'appel…") }
            }
        }
        .confirmationDialog("Clôturer l'appel ?", isPresented: $confirmerCloture, titleVisibility: .visible) {
            if let a = appel { Button("Clôturer") { enregistrer(a, succes: "Appel clôturé.", cloturer: true) } }
        } message: {
            Text(Ecole.confirmationCloture(appel?.attendusListe ?? [], saisies, demi: demi))
        }
        .confirmationDialog("Motif de la correction (obligatoire, tracé)", isPresented: $reouvrir, titleVisibility: .visible) {
            if let a = appel {
                ForEach(Ecole.motifsReouverture, id: \.self) { m in
                    Button(Ecole.libelleMotifReouverture(m)) { rouvrir(a, motif: m) }
                }
            }
        }
        .task(id: "\(classe.id)#\(demi)#\(essai)") { @MainActor in await charger() }
    }
}

// MARK: - Cahier journal

private struct SectionCahierEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    let aujourdhui: String
    @State private var jour: String
    @State private var version = 0

    init(modele: AppModele, classe: ClasseEcole, aujourdhui: String) {
        self.modele = modele; self.classe = classe; self.aujourdhui = aujourdhui
        _jour = State(initialValue: aujourdhui)
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("◀ Veille") { jour = AbsencesPersonnel.jourDecale(jour, -1) ?? jour }
                Spacer()
                Text(dateFr(jour)).font(Academie.police(.headline))
                Spacer()
                Button("Lendemain ▶") { jour = AbsencesPersonnel.jourDecale(jour, 1) ?? jour }
            }
            .padding(.horizontal)
            Chargeur(modele: modele, cle: "cahier:\(classe.id):\(jour):\(version)", charger: {
                direct(try await modele.client!.cahierJournal(classeId: classe.id, jour: jour))
            }) { page, _ in
                CahierPageEcole(modele: modele, classe: classe, jour: jour, page: page) { version += 1 }
                    .id("\(jour)#\(version)")
            }
        }
    }
}

private struct CahierPageEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    let jour: String
    let page: PageCahierJournal?
    let recharger: () -> Void
    @State private var entrees: [EntreeEdition]
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmerVisa = false

    init(modele: AppModele, classe: ClasseEcole, jour: String, page: PageCahierJournal?, recharger: @escaping () -> Void) {
        self.modele = modele; self.classe = classe; self.jour = jour; self.page = page; self.recharger = recharger
        _entrees = State(initialValue: Ecole.editionDepuis(page))
    }

    private var fige: Bool { page?.estVisee ?? false }

    private func reprendre() {
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            let avant = AbsencesPersonnel.jourDecale(jour, -7) ?? jour
            let r: PageCahierJournal?? = await garde(modele, $erreur) { try await modele.client!.cahierJournal(classeId: classe.id, jour: avant) }
            guard let precedente = r else { return }
            let reprises = Ecole.editionDepuis(precedente)
            if reprises.isEmpty {
                erreur = "Aucune page à reprendre le même jour de la semaine précédente."
            } else {
                entrees = Array((entrees + reprises).prefix(Ecole.cahierEntreesMax))
            }
        }
    }

    private func ecrire() {
        if let refus = Ecole.erreurCahier(entrees) { erreur = refus; return }
        envoi = true
        let corps = Ecole.entreesAEnvoyer(entrees)
        Task { @MainActor in
            defer { envoi = false }
            let r: PageCahierJournal? = await garde(modele, $erreur) {
                try await modele.cles.executer("cahier-ecrire:\(classe.id):\(jour):\("\(corps)".hashValue)") { (k: String) async throws -> PageCahierJournal in
                    try await modele.client!.ecrireCahierJournal(classeId: classe.id, jour: jour, entrees: corps, cle: k)
                }
            }
            if r != nil { recharger() }
        }
    }

    private func agir(_ intention: String, _ appel: @escaping (String) async throws -> PageCahierJournal) {
        envoi = true
        Task { @MainActor in
            defer { envoi = false; confirmerVisa = false }
            let r: PageCahierJournal? = await garde(modele, $erreur) {
                try await modele.cles.executer(intention) { (k: String) async throws -> PageCahierJournal in try await appel(k) }
            }
            if r != nil { recharger() }
        }
    }

    var body: some View {
        Form {
            Section { Text(Ecole.resumeCahier(page)).accessibilityAddTraits(.updatesFrequently) }
            ForEach($entrees) { $e in
                Section {
                    Picker("Demi-journée", selection: $e.demiJournee) {
                        ForEach(Ecole.demiJournees, id: \.self) { Text(Ecole.libelleDemiJournee($0)).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    Picker("Domaine", selection: $e.domaine) {
                        ForEach(Ecole.domainesCahier, id: \.self) { Text(Ecole.libelleDomaine($0)).tag($0) }
                    }
                    TextField("Ce qui a été fait", text: $e.contenu, axis: .vertical)
                        .lineLimit(2...8)
                    if !fige {
                        Button("Supprimer cette entrée", role: .destructive) { entrees.removeAll { $0.id == e.id } }
                    }
                }
                .disabled(fige || envoi)
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if !fige {
                Section {
                    Button("Ajouter une entrée") { entrees.append(EntreeEdition()) }
                        .disabled(envoi || entrees.count >= Ecole.cahierEntreesMax)
                    Button("Reprendre la semaine précédente") { reprendre() }
                        .disabled(envoi || entrees.count >= Ecole.cahierEntreesMax)
                    Button("Enregistrer la page") { ecrire() }
                        .disabled(envoi || (entrees.isEmpty && page == nil))
                }
            }
            if let p = page {
                Section {
                    if fige {
                        Button("Rouvrir la page (direction)") {
                            agir("cahier-rouvrir:\(p.id)") { k in try await modele.client!.rouvrirCahierJournal(p.id, cle: k) }
                        }
                        .disabled(envoi)
                    } else {
                        Button("Viser la page (direction)") { confirmerVisa = true }
                            .disabled(envoi || entrees.isEmpty)
                    }
                }
            }
        }
        .confirmationDialog("Viser cette page ?", isPresented: $confirmerVisa, titleVisibility: .visible) {
            if let p = page {
                Button("Viser") {
                    agir("cahier-viser:\(p.id)") { k in try await modele.client!.viserCahierJournal(p.id, cle: k) }
                }
            }
        } message: {
            Text("Une page visée ne peut plus être modifiée sans être rouverte. Pensez à enregistrer d'abord vos changements.")
        }
    }
}

// MARK: - Livret

private struct SectionLivretEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    let jour: String
    @State private var eleveId: String?
    @State private var periode = "T1"
    @State private var version = 0

    var body: some View {
        Chargeur(modele: modele, cle: "livret-eleves:\(classe.id)", charger: {
            direct(try await modele.client!.classeEcole(classe.id, jour: jour))
        }) { detail, _ in
            let eleves = Ecole.elevesTries(detail.eleves ?? [])
            if eleves.isEmpty {
                Text("Aucun élève dans cette classe.").padding()
            } else {
                let eleve = eleves.first { $0.id == eleveId } ?? eleves[0]
                VStack(spacing: 0) {
                    Form {
                        Picker("Élève", selection: Binding(get: { eleve.id }, set: { eleveId = $0 })) {
                            ForEach(eleves) { Text("\($0.prenom) \($0.nom)").tag($0.id) }
                        }
                        Picker("Période", selection: $periode) {
                            ForEach(Ecole.periodes, id: \.self) { Text(Ecole.libellePeriode($0)).tag($0) }
                        }
                    }
                    .frame(maxHeight: 150)
                    Chargeur(modele: modele, cle: "livret:\(detail.classe.anneeId):\(eleve.id):\(periode):\(version)", charger: {
                        direct(try await modele.client!.livretEcole(annee: detail.classe.anneeId, eleve: eleve.id, periode: periode))
                    }) { livret, _ in
                        LivretFicheEcole(modele: modele, annee: detail.classe.anneeId, livret: livret) { version += 1 }
                            .id("\(eleve.id)#\(periode)#\(version)")
                    }
                }
            }
        }
    }
}

private struct LivretFicheEcole: View {
    let modele: AppModele
    let annee: String
    let livret: LivretPeriode
    let recharger: () -> Void
    @State private var choix: [String: String]
    @State private var appreciation: String
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmerVisa = false

    init(modele: AppModele, annee: String, livret: LivretPeriode, recharger: @escaping () -> Void) {
        self.modele = modele; self.annee = annee; self.livret = livret; self.recharger = recharger
        _choix = State(initialValue: Ecole.choixDepuis(livret))
        _appreciation = State(initialValue: livret.appreciation ?? "")
    }

    private func choixBinding(_ d: String) -> Binding<String> {
        Binding(get: { choix[d] ?? "" }, set: { choix[d] = $0.isEmpty ? nil : $0 })
    }

    /// Vise ce qui est enregistré, sans rien réécrire.
    private func viser() {
        envoi = true
        Task { @MainActor in
            defer { envoi = false; confirmerVisa = false }
            let ok: Bool? = await garde(modele, $erreur) {
                _ = try await modele.cles.executer("livret-viser:\(livret.eleveId):\(livret.periode)") { (k: String) async throws -> LivretPeriode in
                    try await modele.client!.viserLivretEcole(annee: annee, eleve: livret.eleveId, periode: livret.periode, cle: k)
                }
                return true
            }
            if ok == true { recharger() }
        }
    }

    /// Enregistre seulement les positions et l'appréciation modifiées.
    private func enregistrer() {
        if let refus = Ecole.erreurAppreciation(appreciation) { erreur = refus; return }
        envoi = true
        let positions = Ecole.positionsAEnvoyer(livret.domaines, Ecole.choixModifies(livret, choix))
        let texte = appreciation.trimmingCharacters(in: .whitespacesAndNewlines)
        Task { @MainActor in
            defer { envoi = false }
            let ok: Bool? = await garde(modele, $erreur) {
                if !positions.isEmpty {
                    _ = try await modele.cles.executer("livret-positions:\(livret.eleveId):\(livret.periode):\(positions.map { "\($0.domaine)=\($0.maitrise)" }.joined(separator: ","))") { (k: String) async throws -> LivretPeriode in
                        try await modele.client!.positionnerLivretEcole(annee: annee, eleve: livret.eleveId, periode: livret.periode, positions: positions, cle: k)
                    }
                }
                if !texte.isEmpty && Ecole.appreciationModifiee(livret, texte) {
                    _ = try await modele.cles.executer("livret-appreciation:\(livret.eleveId):\(livret.periode):\(texte.hashValue)") { (k: String) async throws -> LivretPeriode in
                        try await modele.client!.apprecierLivretEcole(annee: annee, eleve: livret.eleveId, periode: livret.periode, appreciation: texte, cle: k)
                    }
                }
                return true
            }
            if ok == true { recharger() }
        }
    }

    var body: some View {
        Form {
            Section { Text(Ecole.resumeLivret(livret, choix)).accessibilityAddTraits(.updatesFrequently) }
            Section("Domaines") {
                ForEach(livret.domaines, id: \.self) { d in
                    Picker(Ecole.libelleDomaineLivret(d), selection: choixBinding(d)) {
                        Text(Ecole.libelleMaitrise(nil)).tag("")
                        ForEach(Ecole.maitrises, id: \.self) { Text(Ecole.libelleMaitrise($0)).tag($0) }
                    }
                    .disabled(livret.estVise || envoi)
                }
            }
            Section("Appréciation") {
                TextField("Appréciation", text: $appreciation, axis: .vertical)
                    .lineLimit(3...10)
                    .disabled(livret.estVise || envoi)
                if let e = Ecole.erreurAppreciation(appreciation) {
                    Text(e).font(Academie.police(.footnote)).foregroundStyle(.red)
                } else {
                    Text("\(appreciation.trimmingCharacters(in: .whitespacesAndNewlines).count)/\(Ecole.appreciationMax)").font(Academie.police(.footnote))
                }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if !livret.estVise {
                Section {
                    Button("Enregistrer") { enregistrer() }.disabled(envoi)
                    Button("Viser le livret (direction)") { confirmerVisa = true }
                        .disabled(envoi || !Ecole.visaPossible(livret, choix, appreciation))
                    if Ecole.aDesChangements(livret, choix, appreciation) {
                        Text("Enregistrez vos changements avant de viser.").font(Academie.police(.footnote))
                    }
                }
            }
        }
        .confirmationDialog("Viser ce livret ?", isPresented: $confirmerVisa, titleVisibility: .visible) {
            Button("Viser") { viser() }
        } message: {
            Text("Le livret enregistré est visé : il ne peut plus être modifié sans être rouvert sur le web.")
        }
    }
}

// MARK: - Équipe

private struct SectionEquipeEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    let jour: String
    let moi: String?

    var body: some View {
        Chargeur(modele: modele, cle: "equipe:\(classe.id)", charger: {
            direct(try await modele.client!.equipeClasseEcole(classe.id))
        }) { equipe, _ in
            List {
                Section("Équipe de \(Ecole.titreClasse(classe))") {
                    if equipe.isEmpty { Text("Aucune affectation enregistrée pour cette classe.") }
                    ForEach(Ecole.equipeTriee(equipe)) { m in
                        Ligne(titre: Ecole.libelleMembre(m, moi: moi),
                              detail: Ecole.periodeEquipe(m, dateFr: dateFr),
                              droite: Ecole.enPoste(m, jour: jour) ? "En poste" : "Hors période")
                    }
                }
                Section {
                    Text("Les affectations (titulaire, remplaçant, décloisonnement, décharge, ATSEM) se gèrent sur le web.").font(Academie.police(.footnote))
                }
            }
        }
    }
}
#endif
