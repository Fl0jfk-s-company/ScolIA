package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext

// Socle 34 : fiche d'urgence d'un élève. La fiche n'est gardée qu'à l'écran et disparaît en le quittant.

val ecranFicheUrgence = EcranDeclare(FicheUrgenceEleve.MODULE) { m, _, _ -> EcranFicheUrgence(m) }

@Composable
fun EcranFicheUrgence(modele: AppModele) {
    var eleve by remember { mutableStateOf<EleveCherche?>(null) }
    var motif by remember { mutableStateOf<String?>(null) }
    var fiche by remember { mutableStateOf<FicheUrgenceVue?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val contexte = LocalContext.current
    DisposableEffect(Unit) { onDispose { fiche = null } }

    fun appeler(numero: String) {
        val n = FicheUrgenceEleve.composable(numero) ?: return
        runCatching { contexte.startActivity(android.content.Intent(android.content.Intent.ACTION_DIAL, android.net.Uri.parse("tel:$n"))) }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Fiche d'urgence")
        Text(FicheUrgenceEleve.AVERTISSEMENT, style = MaterialTheme.typography.bodySmall)
        OutlinedButton(onClick = { appeler("15") }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Appeler le 15") }
        val f = fiche
        if (f == null) {
            ChoixEleve(modele, eleve, { eleve = it; erreur = null }, "urgence")
            Text("Motif", style = MaterialTheme.typography.titleMedium)
            FicheUrgenceEleve.MOTIFS.forEach { (code, libelle) ->
                FilterChip(selected = motif == code, onClick = { motif = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
            }
            MessageErreur(erreur)
            Button(
                enabled = !envoi && eleve != null && motif != null,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("urgence-ouvrir"),
                onClick = {
                    val e = eleve ?: return@Button
                    val m = motif ?: return@Button
                    envoi = true
                    portee.launch {
                        erreur = executerGeste(modele, FicheUrgenceEleve.MESSAGE_COUPURE) { fiche = modele.client!!.ouvrirFicheUrgence(e.id, m) }
                        envoi = false
                    }
                },
            ) { Text("Ouvrir la fiche") }
        } else {
            Text(listOfNotNull("${f.prenom} ${f.nom}", f.classe).joinToString(" · "), Modifier.testTag("urgence-fiche"), style = MaterialTheme.typography.titleLarge)
            f.dateNaissance?.let { Text("Né(e) le $it") }
            f.contraintes.forEach { Text(it.libelle, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error) }
            if (f.trousseUrgence) Text("Trousse d'urgence : ${f.trousseLieu}")
            Text(f.consigneGenerale)
            f.protocoleUrgence?.let { Text("Protocole : $it") }
            f.urgenceTel?.let { tel -> TextButton(onClick = { appeler(tel) }) { Text("${f.medecinNom ?: "Médecin"} : $tel") } }
            listOf("Responsables" to f.responsables, "Contacts" to f.contacts).forEach { (titre, liste) ->
                if (liste.isNotEmpty()) Text(titre, style = MaterialTheme.typography.titleMedium)
                liste.forEach { p ->
                    Text("${p.nom} · ${p.relation}${if (p.peutRecuperer) " · peut le ou la récupérer" else ""}")
                    listOfNotNull(p.telephone, p.telephone2).forEach { tel ->
                        TextButton(onClick = { appeler(tel) }, modifier = Modifier.heightIn(min = 48.dp)) { Text(tel) }
                    }
                }
            }
            Button(onClick = { fiche = null; eleve = null; motif = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Fermer la fiche") }
        }
    }
}
