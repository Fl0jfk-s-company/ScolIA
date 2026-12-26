#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Cérémonies de remise » (une ligne dans `RegistreEcrans`).
let ecranCeremoniesPersonnel = EcranDeclare(.ceremoniesPersonnel) { EcranCeremoniesPersonnel(modele: $0.modele) }

/// Cérémonies de remise des diplômes côté personnel (socle 38, EX15), miroir de `CeremoniesPersonnel.kt` : créer, suivre les
/// réponses (en nombres), lire la liste des élèves qui peuvent y figurer, envoyer les convocations, marquer tenue ou annuler.
/// L'envoi aux familles et l'annulation demandent une confirmation. Rien n'est gardé hors ligne.
struct EcranCeremoniesPersonnel: View {
    let modele: AppModele
    @State private var ouverte: CeremoniePersonnel?
    @State private var creation = false
    @State private var rechargement = 0

    var body: some View {
        Group {
            if let c = ouverte {
                DetailCeremonie(modele: modele, ceremonie: c) { ouverte = nil; rechargement += 1 }
            } else if creation {
                CreationCeremonie(modele: modele) { creation = false; rechargement += 1 } annuler: { creation = false }
            } else {
                List {
                    Section {
                        Button("Créer une cérémonie") { creation = true }
                        Text(CeremoniesPersonnel.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                    }
                    Section("Cérémonies") {
                        Chargeur(modele: modele, cle: "ceremonies-personnel#\(rechargement)", charger: {
                            direct(CeremoniesPersonnel.ordonner(try await modele.client!.ceremoniesPersonnel()))
                        }) { liste, _ in
                            if liste.isEmpty { Text("Aucune cérémonie préparée.") }
                            ForEach(liste) { c in
                                Button { ouverte = c } label: {
                                    Ligne(titre: c.titre, detail: CeremoniesPersonnel.detail(c))
                                }
                            }
                        }
                    }
                }
                .navigationTitle("Cérémonies de remise")
            }
        }
        .masqueSiCapture()
    }
}

private struct CreationCeremonie: View {
    let modele: AppModele
    let termine: () -> Void
    let annuler: () -> Void
    @State private var titre = ""
    @State private var lieu = ""
    @State private var date = ""
    @State private var heure = ""
    @State private var erreur: String?
    @State private var envoi = false

    private var erreurSaisie: String? { CeremoniesPersonnel.erreurCreation(titre: titre, lieu: lieu, date: date, heure: heure) }

    var body: some View {
        Form {
            Section {
                Button("Les cérémonies") { annuler() }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Nouvelle cérémonie") {
                TextField("Titre", text: $titre)
                TextField("Lieu (facultatif)", text: $lieu)
                TextField("Date (jj/mm/aaaa)", text: $date).keyboardType(.numbersAndPunctuation)
                TextField("Heure (hh:mm)", text: $heure).keyboardType(.numbersAndPunctuation)
                if let e = erreurSaisie, !(titre.isEmpty && date.isEmpty && heure.isEmpty) {
                    Text(e).font(Academie.police(.footnote)).foregroundStyle(.red)
                }
            }
            Section {
                Button("Créer") { creer() }.disabled(envoi || erreurSaisie != nil)
            }
        }
        .navigationTitle("Nouvelle cérémonie")
    }

    private func creer() {
        guard let corps = CeremoniesPersonnel.corpsCreation(titre: titre, lieu: lieu, date: date, heure: heure) else { return }
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer(CeremoniesPersonnel.intentionCreation(corps)) { k in try await modele.client!.creerCeremonie(corps, cle: k) }
                termine()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la cérémonie n'est pas créée. Réessaie, elle ne sera pas créée deux fois."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct DetailCeremonie: View {
    let modele: AppModele
    let ceremonie: CeremoniePersonnel
    let retour: () -> Void
    @State private var etat: String
    @State private var rechargement = 0
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var aConfirmer: TransitionCeremonie?
    @State private var envoi = false

    init(modele: AppModele, ceremonie: CeremoniePersonnel, retour: @escaping () -> Void) {
        self.modele = modele
        self.ceremonie = ceremonie
        self.retour = retour
        _etat = State(initialValue: ceremonie.etat)
    }

    private var courante: CeremoniePersonnel {
        CeremoniePersonnel(id: ceremonie.id, titre: ceremonie.titre, lieu: ceremonie.lieu, aLieuLe: ceremonie.aLieuLe, etat: etat, invites: ceremonie.invites)
    }

    var body: some View {
        List {
            Section {
                Button("Les cérémonies") { retour() }
                Text(CeremoniesPersonnel.detail(courante)).font(Academie.police(.subheadline))
                if let r = resultat { Text(r).font(Academie.police(.footnote)) }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Réponses des familles") {
                Chargeur(modele: modele, cle: "ceremonie-reponses-\(ceremonie.id)#\(rechargement)", charger: {
                    direct(try await modele.client!.reponsesCeremonie(ceremonie.id))
                }) { r, _ in
                    Text(CeremoniesPersonnel.resumeReponses(r))
                    ForEach(CeremoniesPersonnel.pointsDAttention(r), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.red) }
                }
            }
            if etat != "annulee" {
                Section("Liste des élèves") {
                    Chargeur(modele: modele, cle: "ceremonie-liste-\(ceremonie.id)#\(rechargement)", charger: {
                        direct(try await modele.client!.listeCeremonie(ceremonie.id))
                    }) { l, _ in
                        Text(CeremoniesPersonnel.resumeListe(l)).font(Academie.police(.footnote))
                        ForEach(l.lignes) { Text(CeremoniesPersonnel.nomComplet($0)) }
                    }
                }
            }
            let transitions = CeremoniesPersonnel.transitions(etat)
            if !transitions.isEmpty {
                Section {
                    ForEach(transitions) { t in
                        Button(t.libelle) { aConfirmer = t }.disabled(envoi)
                    }
                }
            }
        }
        .confirmationDialog(aConfirmer?.libelle ?? "", isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }), titleVisibility: .visible) {
            if let t = aConfirmer {
                Button("Confirmer", role: t.vers == "annulee" ? .destructive : nil) { appliquer(t) }
            }
        } message: {
            Text(aConfirmer?.confirmation ?? "")
        }
        .navigationTitle(ceremonie.titre)
    }

    private func appliquer(_ t: TransitionCeremonie) {
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                try await modele.cles.executer(CeremoniesPersonnel.intentionEtat(ceremonie.id, t.vers)) { k in try await modele.client!.changerEtatCeremonie(ceremonie.id, vers: t.vers, cle: k) }
                etat = t.vers
                resultat = "\(t.libelle) : fait."
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : rien n'est parti. Réessaie, le geste ne sera pas compté deux fois."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
