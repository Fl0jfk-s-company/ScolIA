#if os(iOS)
import ScolIACore
import SwiftUI

// Appel d'étape d'un voyage (socle 42, VOY-203), possible sans réseau. Miroir de `AppelsVoyage.kt` (écran). La fiche (étapes,
// participants attendus, contacts d'urgence, adultes ; aucune donnée de santé) est gardée chiffrée sur le téléphone ; l'appel est
// noté avec sa clé et l'heure du geste, puis part tout seul au retour du réseau, sans être compté deux fois.

private struct SortieAppel: Identifiable {
    let id: String
    let titre: String
}

struct AppelsEtapeVoyage: View {
    let modele: AppModele
    @State private var sorties: [SortieAppel] = []
    @State private var horsLigne = false
    @State private var charge = false

    var body: some View {
        Group {
            if charge && (!sorties.isEmpty || modele.journalAppelsVoyage.nbEnAttente() > 0) {
                Section("Appel d'étape") {
                    if horsLigne {
                        Text("Hors ligne : la fiche gardée sur le téléphone sert à faire l'appel.").font(.footnote)
                    }
                    ForEach(sorties) { s in
                        NavigationLink {
                            AppelEtapeVue(modele: modele, sortieId: s.id)
                        } label: {
                            Ligne(titre: "Faire l'appel : \(s.titre)")
                        }
                        .accessibilityIdentifier("appel-voyage-\(s.id)")
                    }
                }
            }
        }
        .task {
            guard !charge else { return }
            do {
                let liste = try await modele.client!.voyagesAVenir().filter { AppelsVoyage.appelPossible($0) }
                sorties = liste.map { SortieAppel(id: $0.id, titre: $0.titre) }
                // Préparation : la fiche est prise tant que le réseau est là, pour le jour où il manquera.
                for v in liste {
                    do {
                        let (f, brut) = try await modele.client!.ficheAppelVoyage(v.id)
                        modele.garderFicheAppel(f, brut: brut)
                    } catch ErreurApi.horsLigne {
                        throw ErreurApi.horsLigne
                    } catch ErreurApi.nonAuthentifie {
                        throw ErreurApi.nonAuthentifie
                    } catch {
                        // droit ou état refusé : pas de fiche pour cette sortie
                    }
                }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                horsLigne = true
                sorties = modele.fichesAppelEnCache().map { SortieAppel(id: $0.id, titre: $0.titre) }
            }
            charge = true
        }
    }
}

private struct AppelEtapeVue: View {
    let modele: AppModele
    let sortieId: String
    @State private var fiche: FicheAppelVoyage?
    @State private var prise: Date?
    @State private var erreur: String?
    @State private var etape: String?
    @State private var presents: [String] = []
    @State private var confirmer = false
    @State private var bilan: String?
    @State private var aRetrouver: [String] = []
    @State private var enAttente = 0

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            if let f = fiche {
                if let p = prise {
                    Label("Hors ligne : fiche du \(p.formatted(date: .abbreviated, time: .shortened)).", systemImage: "wifi.slash").font(.footnote)
                }
                Text(AppelsVoyage.libelleEnAttente(enAttente)).font(.footnote)
                if let b = bilan { Text(b).accessibilityAddTraits(.updatesFrequently) }
                if !aRetrouver.isEmpty {
                    Text("À retrouver tout de suite : " + aRetrouver.joined(separator: ", "))
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("appel-voyage-absents")
                }
                if let rv = f.pointRendezVous, !rv.isEmpty { Ligne(titre: "Rendez-vous", detail: rv) }
                Section("Étape") {
                    ForEach(AppelsVoyage.etapesTriees(f)) { e in
                        Button {
                            etape = e.id
                            presents = []
                        } label: {
                            let nom = e.type.isEmpty ? "Étape \(e.ordre)" : e.type
                            Text((etape == e.id ? "✓ " : "") + nom + (e.lieu.map { " · \($0)" } ?? "") + (e.appelRequis ? " · appel requis" : ""))
                        }
                        .accessibilityIdentifier("appel-etape-\(e.id)")
                    }
                    if f.etapes.isEmpty { Text("Aucune étape à appeler pour cette sortie.") }
                }
                if etape != nil {
                    Section("\(presents.count) présent\(presents.count > 1 ? "s" : "") sur \(f.participants.count)") {
                        Button("Tout le monde est là") { presents = AppelsVoyage.attendus(f) }
                            .accessibilityIdentifier("appel-tous")
                        ForEach(f.participants) { p in
                            let ici = presents.contains(p.participantId)
                            Button {
                                if ici { presents.removeAll { $0 == p.participantId } } else { presents.append(p.participantId) }
                            } label: {
                                VStack(alignment: .leading) {
                                    Label("\(p.prenom) \(p.nom)", systemImage: ici ? "checkmark.circle.fill" : "circle")
                                    if !ici {
                                        ForEach(Array(p.contacts.enumerated()), id: \.offset) { _, c in
                                            Text("\(c.relation) : \(c.prenom ?? "") \(c.nom) \(c.telephone ?? "")")
                                                .font(.footnote).foregroundStyle(.secondary)
                                        }
                                    }
                                }
                            }
                            .accessibilityValue(ici ? "présent" : "non compté présent")
                        }
                        Button("Enregistrer l'appel") {
                            if AppelsVoyage.confirmation(nbAbsents: AppelsVoyage.absents(f, presents: presents).count) != nil { confirmer = true } else { enregistrer(f) }
                        }
                        .buttonStyle(.borderedProminent)
                        .accessibilityIdentifier("appel-enregistrer")
                    }
                }
                if !f.adultes.isEmpty {
                    Section("Adultes de la sortie") {
                        ForEach(Array(f.adultes.enumerated()), id: \.offset) { _, a in
                            Ligne(titre: "\(a.prenom ?? "") \(a.nom)".trimmingCharacters(in: .whitespaces), detail: a.telephone, droite: a.role)
                        }
                    }
                }
            }
        }
        .navigationTitle(fiche?.titre ?? "Appel d'étape")
        .confirmationDialog("Absents à l'appel", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { if let f = fiche { enregistrer(f) } }
        } message: {
            let n = fiche.map { AppelsVoyage.absents($0, presents: presents).count } ?? 0
            Text((AppelsVoyage.confirmation(nbAbsents: n) ?? "") + " Les élèves non comptés présents seront signalés à la direction du voyage.")
        }
        .task {
            enAttente = modele.journalAppelsVoyage.nbEnAttente()
            do {
                let (f, brut) = try await modele.client!.ficheAppelVoyage(sortieId)
                modele.garderFicheAppel(f, brut: brut)
                fiche = f
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.interdit, ErreurApi.introuvable {
                erreur = "Information non disponible."
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                if let c = modele.ficheAppelEnCache(sortieId) { fiche = c.fiche; prise = c.prise } else { erreur = "Pas de réseau et aucune fiche sur le téléphone." }
            }
            await envoyer()
        }
    }

    private func enregistrer(_ f: FicheAppelVoyage) {
        guard let e = etape else { return }
        modele.journalAppelsVoyage.noter(sortieId: sortieId, etapeId: e, presents: presents)
        modele.enregistrerJournalAppelsVoyage()
        enAttente = modele.journalAppelsVoyage.nbEnAttente()
        etape = nil
        presents = []
        Task { @MainActor in await envoyer() }
    }

    /// Envoie les lots ; sans réseau, les appels restent au téléphone (rejeu sans doublon côté serveur).
    @MainActor private func envoyer() async {
        while let lot = modele.journalAppelsVoyage.lot(sortieId) {
            do {
                let r = try await modele.client!.envoyerAppelsEtape(sortieId, lot)
                let b = modele.journalAppelsVoyage.appliquerReponse(sortieId: sortieId, r)
                bilan = AppelsVoyage.libelleBilan(b)
                aRetrouver = (fiche?.participants ?? []).filter { b.absentsIds.contains($0.participantId) }.map { "\($0.prenom) \($0.nom)" }
                modele.enregistrerJournalAppelsVoyage()
                enAttente = modele.journalAppelsVoyage.nbEnAttente()
                if r.isEmpty { break }
            } catch ErreurApi.horsLigne {
                bilan = AppelsVoyage.messageCoupure
                break
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
                break
            } catch {
                bilan = error.localizedDescription
                break
            }
        }
        modele.enregistrerJournalAppelsVoyage()
        enAttente = modele.journalAppelsVoyage.nbEnAttente()
    }
}
#endif
