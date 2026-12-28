package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelParent
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.declarerAbsenceAccueil
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.motifsAccueil
import fr.scolia.mobile.core.situationAccueil
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Appel d'un parent » (une ligne dans [RegistreEcrans]). */
val ecranAppelParent = EcranDeclare(AppelParent.MODULE) { m, _, _ -> EcranAppelParent(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Accueil (socle 14, AC8) : chercher l'élève, noter qui appelle, enregistrer l'absence (déclaration d'accueil existante). */
@Composable
fun EcranAppelParent(modele: AppModele) {
    var eleve by remember { mutableStateOf<EleveLigne?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val actuel = eleve
    if (actuel != null) {
        SaisieAppelParent(modele, actuel, fermer = { eleve = null }, fait = { info = it; eleve = null })
        return
    }
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Appel d'un parent")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }) { Text(it, Modifier.padding(16.dp)) }
        }
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Nom ou prénom de l'élève") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("appel-parent-recherche"),
        )
        Button(
            onClick = { if (saisie.trim().length >= 2) terme = saisie.trim() },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Rechercher") }
        if (terme.isNotEmpty()) {
            Chargeur("appel-parent|$terme", modele::sessionPerdue, {
                directe(try { client.listerEleves(terme) } catch (e: ErreurApi.Interdit) { EleveListe() })
            }) { l, _ ->
                Text(FicheEleve.resume(l), style = MaterialTheme.typography.bodyMedium)
                l.eleves.forEach { e ->
                    Ligne(FicheEleve.nomComplet(e), e.classe)
                    OutlinedButton(onClick = { info = null; eleve = e }, modifier = Modifier.heightIn(min = 48.dp).testTag("appel-parent-eleve-${e.id}")) { Text("Déclarer une absence") }
                }
            }
        }
    }
}

@Composable
private fun SaisieAppelParent(modele: AppModele, eleve: EleveLigne, fermer: () -> Unit, fait: (String) -> Unit) {
    val client = modele.client!!
    val nomEleve = FicheEleve.nomComplet(eleve)
    var nom by remember { mutableStateOf("") }
    var qualite by remember { mutableStateOf("") }
    var debutJour by remember { mutableStateOf(LocalDate.now(ZoneId.of("Europe/Paris")).toString()) }
    var finJour by remember { mutableStateOf("") }
    var debutHeure by remember { mutableStateOf("") }
    var finHeure by remember { mutableStateOf("") }
    var motif by remember { mutableStateOf("") }
    var commentaire by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    @Composable
    fun champ(valeur: String, libelle: String, tag: String, change: (String) -> Unit) =
        OutlinedTextField(valeur, change, label = { Text(libelle) }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag(tag))

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre(nomEleve)
        // La situation est une aide : son échec (403 compris) n'empêche pas d'enregistrer l'appel.
        Chargeur("appel-parent-situation-${eleve.id}", modele::sessionPerdue, {
            directe(try { client.situationAccueil(eleve.id) } catch (e: ErreurApi.Interdit) { null } catch (e: ErreurApi.Introuvable) { null })
        }) { s, _ ->
            s?.let { AppelParent.etats(it).forEach { t -> Card(Modifier.fillMaxWidth()) { Text(t, Modifier.padding(12.dp)) } } }
        }
        champ(nom, "Nom de la personne qui appelle", "appel-parent-nom") { nom = it }
        champ(qualite, "Qualité (mère, père, tuteur…)", "appel-parent-qualite") { qualite = it }
        champ(debutJour, "Premier jour (AAAA-MM-JJ)", "appel-parent-debut") { debutJour = it }
        champ(finJour, "Dernier jour (vide : un seul jour)", "appel-parent-fin") { finJour = it }
        champ(debutHeure, "À partir de (HH:MM, facultatif)", "appel-parent-debut-heure") { debutHeure = it }
        champ(finHeure, "Jusqu'à (HH:MM, facultatif)", "appel-parent-fin-heure") { finHeure = it }
        Titre("Motif")
        Chargeur("appel-parent-motifs", modele::sessionPerdue, { directe(AppelParent.motifsProposes(client.motifsAccueil())) }) { motifs, _ ->
            Column(Modifier.selectableGroup()) {
                motifs.forEach { m ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = motif == m.code, role = Role.RadioButton, onClick = { motif = m.code }),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = motif == m.code, onClick = null)
                        Text(m.libelle, Modifier.padding(start = 8.dp))
                    }
                }
            }
        }
        champ(commentaire, "Commentaire (facultatif)", "appel-parent-commentaire") { commentaire = it }
        MessageErreur(erreur)
        Button(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("appel-parent-enregistrer"),
            onClick = {
                erreur = AppelParent.erreur(debutJour, finJour, debutHeure, finHeure, motif, nom, commentaire)
                val corps = AppelParent.corps(eleve.id, debutJour, finJour, debutHeure, finHeure, motif, nom, qualite, commentaire)
                if (corps != null) {
                    envoi = true
                    portee.launch {
                        try {
                            modele.cles.executer(AppelParent.intention(corps)) { k -> client.declarerAbsenceAccueil(corps, k) }
                            fait("Absence de $nomEleve enregistrée : elle sera rapprochée de l'appel.")
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.HorsLigne) {
                            erreur = AppelParent.MESSAGE_COUPURE
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            envoi = false
                        }
                    }
                }
            },
        ) { Text("Enregistrer l'absence") }
        OutlinedButton(onClick = fermer, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Autre élève") }
    }
}
