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
                            Text(a.libelle).font(.headline)
                            Text(Periscolaire.phraseHoraire(a)).font(.subheadline)
                            Text(Periscolaire.phraseEffectif(a)).font(.footnote).foregroundStyle(.secondary)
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
                let inscrits = try await modele.client!.inscriptionsActivite(appel.seance.activiteId)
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
            Text("Aucun élève n'est inscrit à cette activité.")
        } else {
            Section("Séance du \(dateFr(appel.seance.jour))") {
                ForEach(appeles) { e in
                    VStack(alignment: .leading) {
                        Text(e.eleveLibelle.isEmpty ? "Élève" : e.eleveLibelle)
                        Picker(e.eleveLibelle.isEmpty ? "Élève" : e.eleveLibelle, selection: Binding(
                            get: { statuts[e.eleveId] ?? Periscolaire.present },
                            set: { statuts[e.eleveId] = $0 }
                        )) {
                            ForEach(Periscolaire.statuts, id: \.self) { Text(Periscolaire.libelleStatut($0)).tag($0) }
                        }
                        .pickerStyle(.segmented)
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
                        Text(dateFr(jour)).font(.headline)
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
#endif
