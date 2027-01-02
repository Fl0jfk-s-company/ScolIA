#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func aujourdhuiISO() -> String {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

let ecranPeriscolaire = EcranDeclare(.periscolaire) { EcranPeriscolaire(modele: $0.modele) }
let ecranTransport = EcranDeclare(.transport) { EcranTransport(modele: $0.modele) }
let ecranActivitesEnfant = EcranDeclare(.activitesEnfant) { EcranActivitesEnfant(modele: $0.modele) }

/// Périscolaire (socle 43, lot P0), miroir de `Periscolaire.kt` (écran) : l'appel d'une séance d'activité (club,
/// étude, garderie). Créer une activité, inscrire et facturer restent sur le web (D-003) ; le serveur valide l'appel.
struct EcranPeriscolaire: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "activites", charger: { direct(try await modele.client!.activitesPeriscolaires()) }) { liste, _ in
                let l = Periscolaire.activitesAppelables(liste)
                if l.isEmpty { Text("Aucune activité ouverte pour le moment.") }
                ForEach(l) { a in
                    NavigationLink {
                        SeancesActivite(modele: modele, activite: a)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(a.libelle).font(Academie.police(.headline))
                            Text(Periscolaire.phraseHoraire(a)).font(Academie.police(.subheadline))
                            Text(Periscolaire.phraseEffectif(a)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Activités")
    }
}

private struct SeancesActivite: View {
    let modele: AppModele
    let activite: ActivitePeriscolaire

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "seances-\(activite.id)", charger: { direct(try await modele.client!.seancesActivite(activite.id)) }) { seances, _ in
                let l = Periscolaire.seancesAAppeler(seances, aujourdhui: aujourdhuiISO())
                if l.isEmpty { Text("Aucune séance à appeler. Les séances se préparent sur le web.") }
                ForEach(l) { s in
                    NavigationLink {
                        FeuilleAppel(modele: modele, seanceId: s.id)
                    } label: {
                        Ligne(titre: dateFr(s.jour), detail: Periscolaire.libelleEtatSeance(s))
                    }
                }
            }
        }
        .navigationTitle(activite.libelle)
    }
}

private struct FeuilleAppel: View {
    let modele: AppModele
    let seanceId: String

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "appel-\(seanceId)", charger: {
                let appel = try await modele.client!.appelActivite(seanceId)
                let inscrits = try await modele.client!.attendusSeance(seanceId)
                return direct((appel, inscrits))
            }) { donnees, _ in
                Saisie(modele: modele, seanceId: seanceId, appel: donnees.0, inscrits: donnees.1)
            }
        }
        .navigationTitle("Appel")
    }
}

private struct Saisie: View {
    let modele: AppModele
    let seanceId: String
    let appel: AppelActivite
    let inscrits: [InscriptionActivite]
    @State private var statuts: [String: String]
    @State private var envoi = false
    @State private var erreur: String?
    @State private var fait = false

    init(modele: AppModele, seanceId: String, appel: AppelActivite, inscrits: [InscriptionActivite]) {
        self.modele = modele
        self.seanceId = seanceId
        self.appel = appel
        self.inscrits = inscrits
        _statuts = State(initialValue: Periscolaire.statutsInitiaux(inscrits: inscrits, appel: appel))
    }

    var body: some View {
        let appeles = Periscolaire.inscritsAppeles(inscrits)
        if appeles.isEmpty {
            Text("Aucun élève n'est attendu à cette séance.")
        } else {
            Section("Séance du \(dateFr(appel.seance.jour))") {
                ForEach(appeles) { e in
                    VStack(alignment: .leading) {
                        Text(e.eleveLibelle.isEmpty ? "Élève" : e.eleveLibelle)
                        if let annonce = e.annonce { Text(annonce).foregroundStyle(.red) }
                        Picker(e.eleveLibelle.isEmpty ? "Élève" : e.eleveLibelle, selection: Binding(
                            get: { statuts[e.eleveId] ?? Periscolaire.present },
                            set: { statuts[e.eleveId] = $0 }
                        )) {
                            ForEach(Periscolaire.statuts, id: \.self) { Text(Periscolaire.libelleStatut($0)).tag($0) }
                        }
                        .pickerStyle(.segmented)
                        RemiseEnfant(modele: modele, seanceId: seanceId, eleveId: e.eleveId)
                    }
                }
            }
            Section {
                Text(Periscolaire.resume(statuts)).accessibilityAddTraits(.updatesFrequently)
                if fait { Text("Appel enregistré.").foregroundStyle(.green) }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Enregistrer l'appel") {
                    let corps = Periscolaire.corpsAppel(statuts)
                    envoi = true
                    erreur = nil
                    fait = false
                    Task { @MainActor in
                        defer { envoi = false }
                        do {
                            _ = try await modele.cles.executer(Periscolaire.intention(seanceId: seanceId, corps)) { k in
                                try await modele.client!.faireAppelActivite(seanceId, corps, cle: k)
                            }
                            fait = true
                        } catch ErreurApi.nonAuthentifie {
                            modele.sessionPerdue()
                        } catch ErreurApi.appliTropAncienne(let m) {
                            modele.miseAJourRequise = m
                        } catch ErreurApi.horsLigne {
                            erreur = "La connexion a échoué : renvoyez l'appel sans le modifier, il ne sera pas enregistré deux fois."
                        } catch {
                            erreur = error.localizedDescription
                        }
                    }
                }
                .disabled(envoi)
            }
        }
    }
}

/// Transports (socle 43, lot T0) : qui monte à quel arrêt, un jour donné (conducteur, vie scolaire).
struct EcranTransport: View {
    let modele: AppModele
    @State private var ligneId: String?
    @State private var decalage = 0

    private var jour: String {
        let d = Calendar.current.date(byAdding: .day, value: decalage, to: Date()) ?? Date()
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: d)
    }

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "perturbations", charger: { direct(try await modele.client!.perturbationsTransport()) }) { l, _ in
                if !l.isEmpty {
                    Section("Perturbations du jour") {
                        ForEach(l) { Text(PerturbationsTransport.libelle($0)).accessibilityAddTraits(.updatesFrequently) }
                    }
                }
            }
            Chargeur(modele: modele, cle: "lignes", charger: { direct(try await modele.client!.lignesTransport()) }) { lignes, _ in
                if lignes.isEmpty {
                    Text("Aucune ligne de transport n'est créée.")
                } else {
                    let choisie = lignes.first { $0.id == ligneId } ?? lignes[0]
                    if lignes.count > 1 {
                        Picker("Ligne", selection: Binding(get: { choisie.id }, set: { ligneId = $0 })) {
                            ForEach(lignes) { Text($0.libelle).tag($0.id) }
                        }
                    }
                    HStack {
                        Button("‹ Veille") { decalage -= 1 }
                        Spacer()
                        Text(dateFr(jour)).font(Academie.police(.headline))
                        Spacer()
                        Button("Lendemain ›") { decalage += 1 }
                    }
                    .buttonStyle(.borderless)
                    Montees(modele: modele, ligne: choisie, jour: jour)
                }
            }
        }
        .navigationTitle("Qui monte")
    }
}

private struct Montees: View {
    let modele: AppModele
    let ligne: LigneTransport
    let jour: String

    var body: some View {
        Chargeur(modele: modele, cle: "montees-\(ligne.id)-\(jour)", charger: { direct(try await modele.client!.monteesTransport(ligne.id, jour: jour)) }) { montees, _ in
            if montees.isEmpty {
                Text("Personne ne monte ce jour-là.")
            } else {
                Text("\(montees.count) élève\(montees.count > 1 ? "s" : "")").accessibilityAddTraits(.updatesFrequently)
            }
            ForEach(Periscolaire.parArret(montees, ligne: ligne)) { groupe in
                Section(groupe.arret.libelle + (groupe.arret.heureMatin == nil ? "" : " · \(Periscolaire.heureCourte(groupe.arret.heureMatin))")) {
                    ForEach(groupe.eleves) { m in
                        Ligne(titre: m.eleveLibelle.isEmpty ? "Élève" : m.eleveLibelle, detail: "Descend à \(Periscolaire.trajet(m, ligne: ligne).components(separatedBy: "→ ").last ?? "")")
                    }
                }
            }
        }
    }
}

/// Activités de l'enfant (socle 43, lot P1) : la famille inscrit ou retire son enfant (la demande vaut autorisation)
/// et voit les prochaines séances, annulées comprises. Le serveur décide (places, liste d'attente, autorité parentale).
struct EcranActivitesEnfant: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        List {
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
            // Réservé aux parents : en cas de refus ou de panne, la section ne s'affiche pas.
            Chargeur(modele: modele, cle: "etat-cars-\(version)", charger: {
                direct((try? await modele.client!.etatTransports()) ?? [])
            }) { cars, _ in
                ForEach(cars, id: \.self) { c in Text("Transports aujourd'hui : \(c.ligneLibelle), \(c.libelle).") }
            }
            Chargeur(modele: modele, cle: "activites-enfant-\(version)", charger: {
                direct((try await modele.client!.activitesFamille(), try await modele.client!.calendrierPeriscolaire()))
            }) { paire, _ in
                let (activites, seances) = paire
                if activites.isEmpty { Text("Aucune activité n'est ouverte pour vos enfants.") }
                ForEach(activites) { a in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(a.activite.libelle).font(Academie.police(.headline))
                        Text(a.eleveLibelle.isEmpty ? "Élève" : a.eleveLibelle)
                        Text(Periscolaire.phraseHoraire(a.activite)).font(Academie.police(.subheadline))
                        Text(PeriscolaireFamille.libelleEtat(a.inscriptionEtat)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        if a.inscriptionEtat == "proposee", let id = a.inscriptionId {
                            Button("Prendre la place") { accepter(id) }.buttonStyle(.borderedProminent)
                        }
                        Button(a.inscriptionEtat == "proposee" ? "Refuser la place" : (PeriscolaireFamille.inscrit(a) ? "Retirer l'inscription" : "Inscrire mon enfant")) { agir(a) }
                    }
                    .accessibilityElement(children: .contain)
                }
                Section("Prochaines séances") {
                    if seances.isEmpty { Text("Aucune séance prévue dans les 30 prochains jours.") }
                    ForEach(seances) { s in
                        VStack(alignment: .leading) {
                            Ligne(titre: dateFr(s.jour), detail: PeriscolaireFamille.libelleSeance(s), droite: s.absentAnnonce == true ? "Absence annoncée" : s.departAnnonce.map { "Départ annoncé à \($0.prefix(5))" } ?? "")
                            if s.etat != "annulee", let seance = s.seanceId {
                                Button(s.absentAnnonce == true ? "Finalement, viendra" : "Ne viendra pas") {
                                    annoncer(seance, s.eleveId, s.absentAnnonce != true)
                                }
                                .buttonStyle(.bordered)
                                .accessibilityIdentifier("absence-\(seance)-\(s.eleveId)")
                                DepartAnticipe(seance: seance, eleveId: s.eleveId, annonce: s.departAnnonce != nil) { heure, avec, retirer in
                                    annoncerDepart(seance, s.eleveId, heure, avec, retirer)
                                }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Activités de l'enfant")
    }

    private func annoncerDepart(_ seance: String, _ eleveId: String, _ heure: String?, _ avec: String?, _ retirer: Bool) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.client!.annoncerDepartPeriscolaire(seance, eleveId: eleveId, heure: heure, avec: avec, retirer: retirer)
                info = retirer ? "Annonce de départ retirée." : "Départ annoncé. L'enfant reste attendu jusqu'à son départ."
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func annoncer(_ seance: String, _ eleveId: String, _ absent: Bool) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.cles.executer("per-absence:\(seance):\(eleveId):\(absent)") { k in
                    try await modele.client!.annoncerAbsencePeriscolaire(seance, eleveId: eleveId, absent: absent, cle: k)
                }
                info = absent ? "L'établissement est prévenu." : "Absence retirée."
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func accepter(_ id: String) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.cles.executer("per-accepter:\(id)") { k in
                    try await modele.client!.accepterPlaceFamille(id, cle: k)
                }
                info = "La place est prise."
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func agir(_ a: ActiviteFamille) {
        erreur = nil
        Task { @MainActor in
            do {
                if PeriscolaireFamille.inscrit(a), let id = a.inscriptionId {
                    _ = try await modele.cles.executer("per-retrait:\(id)") { k in
                        try await modele.client!.retirerInscriptionFamille(id, cle: k)
                    }
                    info = "Inscription retirée."
                } else {
                    let i = try await modele.cles.executer(PeriscolaireFamille.intentionInscription(activiteId: a.activite.id, eleveId: a.eleveId)) { k in
                        try await modele.client!.demanderInscription(a.activite.id, eleveId: a.eleveId, cle: k)
                    }
                    info = i.etat == "attente" ? "L'activité est complète : liste d'attente." : "Inscription enregistrée."
                }
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Remise en fin d'activité : seules les personnes habilitées aujourd'hui sont proposées (le serveur contrôle et refuse le reste).
private struct RemiseEnfant: View {
    let modele: AppModele
    let seanceId: String
    let eleveId: String
    @State private var ouverte = false
    @State private var info: String?
    @State private var erreur: String?

    var body: some View {
        DisclosureGroup("Remise de l'enfant", isExpanded: $ouverte) {
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "remise-\(seanceId)-\(eleveId)", charger: {
                direct(try await modele.client!.personnesHabilitees(seanceId, eleveId: eleveId))
            }) { l, _ in
                if l.isEmpty { Text(PeriscolaireRemise.aucune) }
                ForEach(l) { p in
                    Button("Remettre à " + PeriscolaireRemise.libelle(p)) { remettre(p) }
                }
            }
        }
    }

    private func remettre(_ p: PersonneHabilitee) {
        erreur = nil
        Task { @MainActor in
            do {
                _ = try await modele.cles.executer(PeriscolaireRemise.intention(seanceId: seanceId, eleveId: eleveId)) { k in
                    try await modele.client!.remettreEleve(seanceId, eleveId: eleveId, personneId: p.personneId, cle: k)
                }
                info = "Remise enregistrée."
                ouverte = false
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Départ anticipé annoncé : l'enfant reste attendu jusqu'à son départ.
private struct DepartAnticipe: View {
    let seance: String
    let eleveId: String
    let annonce: Bool
    let envoyer: (String?, String?, Bool) -> Void
    @State private var ouvert = false
    @State private var heure = Date()
    @State private var avec = ""

    var body: some View {
        VStack(alignment: .leading) {
            Button("Partira plus tôt") { ouvert.toggle() }
                .buttonStyle(.borderless)
                .accessibilityIdentifier("depart-\(seance)-\(eleveId)")
            if ouvert {
                DatePicker("Heure du départ", selection: $heure, displayedComponents: .hourAndMinute)
                TextField("Qui vient (facultatif)", text: $avec)
                Button("Annoncer le départ") {
                    let c = Calendar.current.dateComponents([.hour, .minute], from: heure)
                    envoyer(String(format: "%02d:%02d:00", c.hour ?? 0, c.minute ?? 0), avec.isEmpty ? nil : avec, false)
                    ouvert = false
                }
                .buttonStyle(.bordered)
                if annonce {
                    Button("Retirer l'annonce") { envoyer(nil, nil, true); ouvert = false }
                        .buttonStyle(.borderless)
                }
            }
        }
    }
}
#endif
