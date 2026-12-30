#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Retards » (une ligne dans `RegistreEcrans`).
let ecranRetards = EcranDeclare(RetardsModule.retards) { EcranRetards(modele: $0.modele) }

/// Retards et billets d'entrée (socle 12, AS7a), miroir de `Retards.kt` : l'élève arrive en retard, la vie scolaire le
/// choisit, note l'heure et le motif ; le serveur numérote le billet et corrige l'appel. Envoi après confirmation.
/// Retards collectifs, annulation et retards répétés : sur le web.
struct EcranRetards: View {
    let modele: AppModele
    @State private var recherche = ""
    @State private var trouves: [EleveLigne] = []
    @State private var eleve: EleveLigne?
    @State private var heure = ""
    @State private var minutes = ""
    @State private var motif = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var cherche = false
    @State private var erreur: String?
    @State private var recu: RetardMobile?
    @State private var rechargement = 0

    private var erreurHeure: String? { Retards.erreurHeure(heure) }
    private var erreurMinutes: String? { Retards.erreurMinutes(minutes) }

    private func chercher() {
        guard FicheEleve.termeRecevable(recherche), !recherche.trimmingCharacters(in: .whitespaces).isEmpty else {
            erreur = "Saisissez au moins 2 caractères du nom ou du prénom."
            return
        }
        cherche = true
        erreur = nil
        Task { @MainActor in
            defer { cherche = false }
            do {
                trouves = try await modele.client!.listerEleves(recherche).eleves
                if trouves.isEmpty { erreur = "Aucun élève ne correspond." }
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        Form {
            Section {
                Text("Un élève arrive en retard : choisissez-le, indiquez l'heure d'arrivée et le motif. Le billet d'entrée est numéroté et l'appel corrigé.")
                    .font(Academie.police(.subheadline))
            }
            if let r = recu {
                Section {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(Retards.confirmation(r)).font(Academie.police(.headline))
                        if (r.lignesCorrigees ?? 0) > 0 { Text("\(r.lignesCorrigees ?? 0) séance(s) corrigée(s) : absent devient en retard.") }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            if let choisi = eleve {
                Section("Le retard") {
                    Text("Élève : \(FicheEleve.nomComplet(choisi))").font(Academie.police(.headline))
                    TextField("Heure d'arrivée (ex. 08:20)", text: $heure)
                        .keyboardType(.numbersAndPunctuation)
                    if tente, let e = erreurHeure { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    Picker("Motif", selection: $motif) {
                        Text("Choisir").tag("")
                        ForEach(Retards.motifs, id: \.self) { Text(Retards.libelleMotif($0)).tag($0) }
                    }
                    TextField("Minutes de retard (facultatif)", text: $minutes)
                        .keyboardType(.numberPad)
                    if let e = erreurMinutes { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                    else { Text("À remplir seulement si l'élève n'avait aucun cours en cours.").font(Academie.police(.footnote)) }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Enregistrer le billet d'entrée") {
                        tente = true
                        if motif.isEmpty { erreur = "Choisissez le motif." }
                        else if erreurHeure == nil && erreurMinutes == nil { erreur = nil; confirmer = true }
                    }
                    .disabled(envoi)
                    Button("Changer d'élève") { eleve = nil; erreur = nil; tente = false }
                }
            } else {
                Section("L'élève") {
                    TextField("Rechercher un élève (nom, prénom)", text: $recherche)
                        .autocorrectionDisabled()
                        .submitLabel(.search)
                        .onSubmit { chercher() }
                    Button("Chercher") { chercher() }
                        .disabled(cherche || recherche.trimmingCharacters(in: .whitespaces).isEmpty)
                    if let e = erreur { MessageErreur(texte: e) }
                    ForEach(trouves) { e in
                        Button("\(FicheEleve.nomComplet(e))\(e.classe.map { " · \($0)" } ?? "")") {
                            eleve = e; recu = nil; erreur = nil
                        }
                    }
                }
            }
            Section("Retards du jour") {
                Chargeur(modele: modele, cle: "retards-jour#\(rechargement)", charger: {
                    direct(try await modele.client!.retardsDuJour())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun retard enregistré aujourd'hui.") }
                    ForEach(liste) { r in
                        Ligne(titre: (r.eleveNom?.isEmpty == false) ? r.eleveNom! : "Élève",
                              detail: Retards.resume(r) + ((r.annule ?? false) ? " · annulé" : ""))
                    }
                }
            }
        }
        .confirmationDialog("Enregistrer ce retard ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") {
                guard let choisi = eleve else { return }
                let c = Retards.corps(eleveId: choisi.id, arrivee: heure, motif: motif, minutes: minutes)
                envoi = true
                erreur = nil
                Task { @MainActor in
                    defer { envoi = false }
                    do {
                        recu = try await modele.client!.enregistrerBilletEntree(c)
                        eleve = nil
                        heure = ""
                        minutes = ""
                        tente = false
                        rechargement += 1
                    } catch ErreurApi.nonAuthentifie {
                        modele.sessionPerdue()
                    } catch ErreurApi.appliTropAncienne(let m) {
                        modele.miseAJourRequise = m
                    } catch ErreurApi.horsLigne {
                        erreur = Retards.messageCoupure
                    } catch {
                        erreur = error.localizedDescription
                    }
                }
            }
        } message: {
            Text("\(eleve.map { FicheEleve.nomComplet($0) } ?? "") arrive à \(heure.trimmingCharacters(in: .whitespaces)) (\(Retards.libelleMotif(motif).lowercased())). La famille en sera informée.")
        }
        .navigationTitle("Retards")
    }
}
#endif
