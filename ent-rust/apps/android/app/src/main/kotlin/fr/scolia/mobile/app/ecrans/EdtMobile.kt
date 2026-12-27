package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AgendaMobile
import fr.scolia.mobile.core.ChangementEdt
import fr.scolia.mobile.core.EdtDemande
import fr.scolia.mobile.core.EdtMobile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SemaineEdt
import fr.scolia.mobile.core.annulerDemandeEdt
import fr.scolia.mobile.core.changementsEdt
import fr.scolia.mobile.core.deciderDemandeEdt
import fr.scolia.mobile.core.demandesEdt
import fr.scolia.mobile.core.edtDemain
import fr.scolia.mobile.core.fileDemandesEdt
import fr.scolia.mobile.core.repondreEchangeEdt
import java.time.LocalDate
import kotlinx.coroutines.launch

val ecranEdtDemain = EcranDeclare(EdtMobile.MODULE_DEMAIN) { m, _, _ -> EcranDemain(m) }
val ecranEdtDemandes = EcranDeclare(EdtMobile.MODULE_DEMANDES) { m, c, _ -> EcranDemandesEdt(m, c) }

private fun <T> frais(v: T) = Lecture(v, false, System.currentTimeMillis())

// ---------- Ma semaine ----------

/** Semaine avec ses changements. `eleveId` nul : la sienne (personnel). */
@Composable
fun MaSemaine(modele: AppModele, moi: String, eleveId: String?) {
    val lecteur = modele.lecteur!!
    var decalage by rememberSaveable { mutableIntStateOf(0) }
    val lundi = EdtMobile.lundi(LocalDate.now(), decalage)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (eleveId != null) ChangementsEdt(modele, eleveId)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ decalage-- }, Modifier.heightIn(min = 48.dp).testTag("semaine-avant")) { Text("Précédente") }
            OutlinedButton({ decalage = 0 }, Modifier.heightIn(min = 48.dp), enabled = decalage != 0) { Text("Cette semaine") }
            OutlinedButton({ decalage++ }, Modifier.heightIn(min = 48.dp).testTag("semaine-apres")) { Text("Suivante") }
        }
        Chargeur("semaine-${eleveId ?: "moi"}-$lundi", modele::sessionPerdue, {
            val l = lecteur.lire(EdtMobile.cheminSemaine(lundi.toString(), eleveId), SemaineEdt.serializer())
            // Les changements ne servent qu'à signaler une salle changée : leur échec ne masque pas la semaine.
            val changements: List<ChangementEdt> = if (eleveId == null || l.horsLigne) emptyList() else try {
                modele.client!!.changementsEdt(eleveId, lundi.toString(), lundi.plusDays(6).toString())
            } catch (e: ErreurApi.NonAuthentifie) {
                throw e
            } catch (e: ErreurApi) {
                emptyList()
            }
            Lecture(l.valeur to changements, l.horsLigne, l.horodatageMs)
        }) { (semaine, changements), _ ->
            Titre("Semaine du ${AgendaMobile.titreJour(semaine.lundi)}" + (semaine.semaineAb?.let { " (semaine $it)" } ?: ""))
            val jours = EdtMobile.jours(semaine)
            if (jours.isEmpty()) Text("Aucun cours cette semaine.", Modifier.testTag("semaine-vide"))
            jours.forEach { j ->
                Text(AgendaMobile.titreJour(j), style = MaterialTheme.typography.titleMedium)
                semaine.joursFermes.firstOrNull { it.jour == j }?.let { Text("Établissement fermé : ${it.libelle}") }
                EdtMobile.seancesDu(semaine, j).forEach { s ->
                    val change = EdtMobile.changement(s, moi, changements)
                    Ligne(
                        EdtMobile.titreSeance(s),
                        listOfNotNull(change, EdtMobile.detailSeance(s, eleveId == null).takeIf { it.isNotBlank() }).joinToString(" · "),
                        modifier = Modifier.testTag("seance-${s.statut}"),
                    )
                }
                HorizontalDivider()
            }
        }
    }
}

// ---------- Demain ----------

@Composable
fun EcranDemain(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demain")
        Chargeur("edt-demain", modele::sessionPerdue, { frais(client.edtDemain()) }) { t, _ ->
            Text(AgendaMobile.titreJour(t.jour), style = MaterialTheme.typography.titleMedium)
            Ligne("Intervenants absents", null, "${t.intervenantsAbsents.size}")
            Ligne("Remplacements à faire", null, "${t.remplacementsAFaire}", Modifier.testTag("demain-a-faire"))
            Ligne("Remplacements faits", null, "${t.remplacementsFaits}")
            Ligne("Salles fermées", null, "${t.sallesFermees.size}")
            Ligne("Séances à déplacer (salles fermées)", null, "${t.sallesFermees.sumOf { it.nbSeancesADeplacer }}")
            Ligne("Changements", EdtMobile.resumeChangements(t.changements))
            Titre("Séances non assurées")
            if (t.seancesNonAssurees.isEmpty()) Text("Aucune.")
            t.seancesNonAssurees.forEach {
                Ligne("${it.heureDebut.take(5)}–${it.heureFin.take(5)} · ${it.classe}", EdtMobile.raisonNonAssuree(it.raison))
            }
            Titre("Permanence attendue")
            if (t.permanences.isEmpty()) Text("Aucune.")
            t.permanences.forEach {
                Ligne("${it.heureDebut.take(5)}–${it.heureFin.take(5)}", null, "${it.effectif} élève(s)")
            }
        }
    }
}

// ---------- Demandes ----------

private data class GesteEdt(val demande: EdtDemande, val type: String)

@Composable
fun EcranDemandesEdt(modele: AppModele, c: EtatConnexion.Connecte) {
    val client = modele.client!!
    val moi = c.me.userId
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var geste by remember { mutableStateOf<GesteEdt?>(null) }
    var motif by remember { mutableStateOf("") }

    fun envoyer(g: GesteEdt) {
        val d = g.demande
        val m = motif
        envoi = true
        erreur = null
        info = null
        portee.launch {
            try {
                modele.cles.executer<Unit>("edt-demande:${d.id}:${g.type}:${m.trim()}") { k ->
                    when (g.type) {
                        "annuler" -> { client.annulerDemandeEdt(d.id, k); info = "Demande annulée." }
                        "echange-oui" -> { client.repondreEchangeEdt(d.id, true, k); info = "Échange accepté : il attend la décision." }
                        "echange-non" -> { client.repondreEchangeEdt(d.id, false, k); info = "Échange refusé." }
                        else -> info = EdtMobile.messageDecision(client.deciderDemandeEdt(d.id, g.type == "accepter", m, k))
                    }
                }
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
                geste = null
                version++
            }
        }
    }

    fun demander(d: EdtDemande, type: String) {
        motif = ""
        geste = GesteEdt(d, type)
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Demandes d'emploi du temps")
        info?.let { Text(it, Modifier.testTag("edt-demande-info")) }
        MessageErreur(erreur)
        // Les sections suivent les droits du compte ; le serveur reste juge de chaque geste.
        Chargeur("edt-droits", modele::sessionPerdue, { frais(client.mesDroits()) }) { droits, _ ->
            val faire = droits.any { it.action == EdtMobile.DROIT_FAIRE }
            val traiter = droits.any { it.action == EdtMobile.DROIT_TRAITER }
            if (faire) {
                Text("Mes demandes", style = MaterialTheme.typography.titleMedium)
                Chargeur("mes-$version", modele::sessionPerdue, { frais(client.demandesEdt()) }) { l, _ ->
                    if (l.isEmpty()) Text("Aucune demande. Le dépôt se fait sur le web.")
                    EdtMobile.trier(l, moi).forEach { d ->
                        Ligne("${EdtMobile.nature(d.nature)} · ${EdtMobile.etat(d)}", "${EdtMobile.origine(d, moi)} · ${EdtMobile.detail(d)}".trimEnd(' ', '·'))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (EdtMobile.aRepondre(d, moi)) {
                                Button({ demander(d, "echange-oui") }, Modifier.heightIn(min = 48.dp).testTag("edt-echange-oui-${d.id}"), enabled = !envoi) { Text("Accepter") }
                                OutlinedButton({ demander(d, "echange-non") }, Modifier.heightIn(min = 48.dp).testTag("edt-echange-non-${d.id}"), enabled = !envoi) { Text("Refuser") }
                            }
                            if (EdtMobile.annulable(d, moi)) {
                                OutlinedButton({ demander(d, "annuler") }, Modifier.heightIn(min = 48.dp).testTag("edt-annuler-${d.id}"), enabled = !envoi) { Text("Annuler ma demande") }
                            }
                        }
                        HorizontalDivider()
                    }
                }
            }
            if (traiter) {
                Text("À décider", style = MaterialTheme.typography.titleMedium)
                Chargeur("file-$version", modele::sessionPerdue, { frais(client.fileDemandesEdt()) }) { l, _ ->
                    if (l.isEmpty()) Text("Aucune demande en attente.")
                    l.forEach { d ->
                        Ligne(EdtMobile.nature(d.nature), EdtMobile.detail(d))
                        if (EdtMobile.decidable(d, moi)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button({ demander(d, "accepter") }, Modifier.heightIn(min = 48.dp).testTag("edt-accepter-${d.id}"), enabled = !envoi) { Text("Accepter") }
                                OutlinedButton({ demander(d, "refuser") }, Modifier.heightIn(min = 48.dp).testTag("edt-refuser-${d.id}"), enabled = !envoi) { Text("Refuser") }
                            }
                        }
                        HorizontalDivider()
                    }
                }
            }
        }
    }

    geste?.let { g ->
        val decision = g.type == "accepter" || g.type == "refuser"
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) geste = null },
            title = {
                Text(
                    when (g.type) {
                        "annuler" -> "Annuler cette demande ?"
                        "echange-oui" -> "Accepter cet échange ?"
                        "echange-non" -> "Refuser cet échange ?"
                        "accepter" -> "Accepter la demande ?"
                        else -> "Refuser la demande ?"
                    },
                )
            },
            text = {
                Column {
                    Text("${EdtMobile.nature(g.demande.nature)}. ${EdtMobile.detail(g.demande)}")
                    if (g.type == "accepter") Text("L'emploi du temps sera modifié.")
                    if (decision) {
                        OutlinedTextField(
                            motif,
                            { motif = it.take(EdtMobile.MAX_MOTIF) },
                            Modifier.fillMaxWidth().testTag("edt-motif"),
                            label = { Text(if (g.type == "refuser") "Motif (obligatoire)" else "Motif (facultatif)") },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(
                    { envoyer(g) },
                    Modifier.testTag("edt-confirmer"),
                    enabled = !envoi && (!decision || EdtMobile.decisionValide(g.type == "accepter", motif)),
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton({ geste = null }, enabled = !envoi) { Text("Retour") } },
        )
    }
}
