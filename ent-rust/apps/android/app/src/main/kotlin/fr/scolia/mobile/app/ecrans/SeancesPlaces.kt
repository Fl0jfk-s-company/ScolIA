package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DemandeInscriptionSeance
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SeanceDetail
import fr.scolia.mobile.core.SeancesPlaces
import fr.scolia.mobile.core.desinscrireSeance
import fr.scolia.mobile.core.inscrireSeance
import fr.scolia.mobile.core.seancePlaces
import fr.scolia.mobile.core.seancesPlaces
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Inscriptions aux séances » (une ligne dans [RegistreEcrans]). */
val ecranSeancesPlaces = EcranDeclare(SeancesPlaces.MODULE) { m, _, _ -> EcranSeancesPlaces(m) }

/** Séances à places (socle 19, AG6) : lecture directe ; inscrire et désinscrire sont confirmés. */
@Composable
fun EcranSeancesPlaces(modele: AppModele) {
    val client = modele.client!!
    var choisie by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }

    BackHandler(enabled = choisie != null) { choisie = null }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Inscriptions aux séances")
        val id = choisie
        if (id == null) {
            OutlinedButton(onClick = { version++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
            Chargeur("seances-$version", modele::sessionPerdue, {
                Lecture(client.seancesPlaces().sessions, false, System.currentTimeMillis())
            }) { liste, _ ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (liste.isEmpty()) Text("Aucune séance proposée.")
                    liste.forEach { s ->
                        Text(s.titre, style = MaterialTheme.typography.titleSmall)
                        s.prochainJour?.let { Text(SeancesPlaces.jour(it)) }
                        if (s.statut == "annulee") Text("Annulée")
                        OutlinedButton(onClick = { choisie = s.id }, modifier = Modifier.heightIn(min = 48.dp).testTag("seance-${s.id}")) { Text("Ouvrir") }
                        HorizontalDivider()
                    }
                }
            }
        } else {
            OutlinedButton(onClick = { choisie = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux séances") }
            Chargeur("seance-$id-$version", modele::sessionPerdue, {
                Lecture(client.seancePlaces(id), false, System.currentTimeMillis())
            }) { d, _ -> DetailSeance(modele, d) { version++ } }
        }
    }
}

/** Geste en attente de confirmation : intitulé et action. */
private data class GestePlaces(
    val question: String,
    val intention: String,
    /** Intentions sœurs à oublier après un succès (même inscription, autre nombre d'accompagnants). */
    val famille: String? = null,
    val action: suspend (String) -> Unit,
)

@Composable
private fun DetailSeance(modele: AppModele, d: SeanceDetail, recharger: () -> Unit) {
    val client = modele.client!!
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var geste by remember { mutableStateOf<GestePlaces?>(null) }
    var eleve by remember { mutableStateOf(d.eleves.singleOrNull()?.eleveId) }
    var accompagnants by remember { mutableIntStateOf(0) }
    val portee = rememberCoroutineScope()

    fun executer(g: GestePlaces) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer(g.intention, g.famille) { k -> g.action(k) }
                recharger()
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : la demande n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch (x: Exception) {
                erreur = x.message
            } finally {
                envoi = false
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(d.titre, style = MaterialTheme.typography.titleMedium)
        d.description?.let { Text(it) }
        d.limiteLe?.let { Text("Inscriptions jusqu'au ${SeancesPlaces.jour(it)}") }
        if (d.statut == "annulee") Text("Annulée" + d.motifAnnulation?.let { " : $it" }.orEmpty())
        MessageErreur(erreur)
        if (d.eleves.size > 1) {
            Text("Pour quel élève ?")
            d.eleves.forEach { e ->
                OutlinedButton(onClick = { eleve = e.eleveId }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text((if (eleve == e.eleveId) "✓ " else "") + e.nom)
                }
            }
        }
        if (d.jePeuxInscrire && d.accompagnantsMax > 0) {
            Text("Accompagnants : $accompagnants (${d.accompagnantsMax} au plus)")
            OutlinedButton(onClick = { if (accompagnants < d.accompagnantsMax) accompagnants++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Ajouter un accompagnant") }
            OutlinedButton(onClick = { if (accompagnants > 0) accompagnants-- }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retirer un accompagnant") }
        }
        d.creneaux.forEach { c ->
            HorizontalDivider()
            Text(SeancesPlaces.quand(c), style = MaterialTheme.typography.titleSmall)
            c.lieu?.let { Text("Lieu : $it") }
            Text(if (c.annule) "Créneau annulé" + c.motifAnnulation?.let { " : $it" }.orEmpty() else SeancesPlaces.places(c))
            d.inscriptions.filter { it.creneauId == c.id }.forEach { i ->
                Text("${i.eleveNom} : ${SeancesPlaces.libelleStatut(i.statut)}")
                if (SeancesPlaces.peutDesinscrire(d, i)) {
                    OutlinedButton(
                        enabled = !envoi,
                        onClick = {
                            geste = GestePlaces("Désinscrire ${i.eleveNom} ?", "seance-desinscrire:${i.id}") { k -> client.desinscrireSeance(i.id, k) }
                        },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("seance-desinscrire-${i.id}"),
                    ) { Text("Désinscrire") }
                }
            }
            val choisi = eleve
            if (choisi != null && SeancesPlaces.peutInscrire(d, c, choisi)) {
                Button(
                    enabled = !envoi,
                    onClick = {
                        val demande = DemandeInscriptionSeance(choisi, accompagnants)
                        geste = GestePlaces("Inscrire sur le créneau du ${SeancesPlaces.quand(c)} ?", "seance-inscrire:${c.id}:$choisi:${demande.accompagnants}", "seance-inscrire:${c.id}:$choisi:") { k ->
                            client.inscrireSeance(c.id, demande, k)
                        }
                    },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("seance-inscrire-${c.id}"),
                ) { Text("Inscrire") }
            }
        }
    }

    geste?.let { g ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { geste = null },
            title = { Text(g.question) },
            text = { Text(d.titre) },
            confirmButton = { TextButton(modifier = Modifier.testTag("seance-confirmer"), onClick = { geste = null; executer(g) }) { Text("Confirmer") } },
            dismissButton = { TextButton(onClick = { geste = null }) { Text("Retour") } },
        )
    }
}
