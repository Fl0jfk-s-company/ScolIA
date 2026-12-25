package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class ConventionsStageTest {
    private val c = MaConvention("s1", "Léa Martin", "Atelier du Port", "2027-01-04", "2027-01-08", "a_signer", true)

    @Test
    fun `detail et compte rendu`() {
        assertEquals("Atelier du Port · du 04/01/2027 au 08/01/2027 · À signer", ConventionsStage.detail(c))
        assertEquals("Signée", ConventionsStage.etat(c.copy(etat = "signee", aSigner = false)))
        assertEquals("Votre lien de signature est parti par courriel.", ConventionsStage.compteRendu(EnvoisConvention(1)))
    }
}
