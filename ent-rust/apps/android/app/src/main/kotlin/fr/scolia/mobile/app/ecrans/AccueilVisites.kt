package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccueilVisites
import fr.scolia.mobile.core.CreneauPo
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RdvInscription
import fr.scolia.mobile.core.VisiteurSansRendezVous
import fr.scolia.mobile.core.ajouterVisiteur
import fr.scolia.mobile.core.editionsPortesOuvertes
import fr.scolia.mobile.core.marquerRendezVous
import fr.scolia.mobile.core.planningPortesOuvertes
import fr.scolia.mobile.core.pointerVisiteur
import fr.scolia.mobile.core.rendezVousInscription
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Jour J des portes ouvertes et rendez-vous d'inscription. Aucun cache hors ligne : données de familles. */
@Composable
fun EcranAccueilVisites(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    fun agir(f: suspend () -> Unit) {
        portee.launch {
            try {
                f()
                erreur = null
                version++
            } catch (e: ErreurApi) {
                erreur = e.message
            }
        }
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        erreur?.let { MessageErreur(it) }
        Titre("Portes ouvertes")
        Chargeur("po-$version", modele::sessionPerdue, {
            val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
            val edition = AccueilVisites.editionCourante(client.editionsPortesOuvertes(), aujourdhui)
            Lecture(edition?.let { client.planningPortesOuvertes(it.id) }, false, System.currentTimeMillis())
        }) { planning, _ ->
            if (planning == null) {
                Text("Aucune journée portes ouvertes en cours.", Modifier.testTag("po-vide"))
            } else {
                Text("${planning.edition.titre} · ${planning.edition.venus} présent(s) sur ${planning.edition.inscrits}")
                planning.creneaux.forEach { c ->
                    CartePo(
                        c,
                        pointer = { id, action -> agir { client.pointerVisiteur(id, action) } },
                        ajouter = { nom -> agir { client.ajouterVisiteur(VisiteurSansRendezVous(c.id, nom)) } },
                    )
                }
            }
        }
        Chargeur("rdv-inscription-$version", modele::sessionPerdue, {
            // Réservé à qui gère les inscriptions : pour les autres, la rubrique n'apparaît pas.
            val liste = try {
                client.rendezVousInscription()
            } catch (e: ErreurApi.Interdit) {
                null
            }
            Lecture(liste, false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste != null) {
                Titre("Rendez-vous d'inscription")
                if (liste.isEmpty()) Text("Aucun rendez-vous à venir.", Modifier.testTag("rdv-insc-vide"))
                liste.forEach { r -> CarteRdv(r) { action -> agir { client.marquerRendezVous(r.id, action) } } }
            }
        }
    }
}

@Composable
private fun CartePo(c: CreneauPo, pointer: (String, String) -> Unit, ajouter: (String) -> Unit) {
    var nom by remember(c.id) { mutableStateOf("") }
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(AccueilVisites.titreCreneau(c), style = MaterialTheme.typography.titleMedium)
            c.visiteurs.forEach { v ->
                Text("${v.nom} ${v.prenom} · ${v.nbPersonnes} pers. ${v.telephone}" + if (v.statut == "annule") " · annulé" else "")
                AccueilVisites.gestePointage(v)?.let { action ->
                    TextButton(onClick = { pointer(v.id, action) }) { Text(if (action == "venu") "Pointer" else "Retirer le pointage") }
                }
            }
            OutlinedTextField(nom, { nom = it }, label = { Text("Visiteur sans rendez-vous") }, singleLine = true)
            TextButton(onClick = { ajouter(nom.trim()); nom = "" }, enabled = nom.isNotBlank()) { Text("Ajouter") }
        }
    }
}

@Composable
private fun CarteRdv(r: RdvInscription, marquer: (String) -> Unit) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("${r.elevePrenom} ${r.eleveNom} · ${r.niveau}", style = MaterialTheme.typography.titleMedium)
            Text("${AccueilVisites.moment(r.debut)} · ${r.direction}")
            Text("${r.responsableNom} ${r.telephone}")
            if (r.fratrie.isNotEmpty()) Text("Fratrie : ${r.fratrie.joinToString()}")
            if (r.statut == "confirme") {
                Row {
                    TextButton(onClick = { marquer("honore") }) { Text("Est venu") }
                    TextButton(onClick = { marquer("non_venu") }) { Text("N'est pas venu") }
                }
            }
        }
    }
}

val ecranAccueilVisites = EcranDeclare(AccueilVisites.MODULE) { m, _, _ -> EcranAccueilVisites(m) }
