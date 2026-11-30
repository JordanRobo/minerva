<script lang="ts">
	import { Label } from 'bits-ui';
	import Icon from '../icons/Icon.svelte';
	import Input from './Input.svelte';
	import PasswordInput from './PasswordInput.svelte';
	import Textarea from './Textarea.svelte';

	let {
		id,
		label,
		hint,
		error,
		input = 'text',
		value = $bindable(''),
		...inputRest
	}: {
		id: string;
		label: string;
		hint?: string;
		error?: string;
		input?: 'text' | 'password' | 'textarea';
		value?: string;
	} & Record<string, unknown> = $props();

	// The input points at this field's hint/error text so a screen reader
	// reads the message on focus.
	const describedBy = $derived(
		[hint ? `${id}-hint` : null, error ? `${id}-error` : null].filter(Boolean).join(' ') || undefined
	);
</script>

<div class="field">
	<!-- Bits UI Label (D18): the child snippet keeps the <label> in this
	     component's scope so the .field > label styles still apply; `for`
	     flows back through props. -->
	<Label.Root for={id}>
		{#snippet child({ props })}
			<label {...props}>{label}</label>
		{/snippet}
	</Label.Root>
	{#if input === 'password'}
		<PasswordInput
			id={id}
			bind:value
			aria-describedby={describedBy}
			aria-invalid={error ? true : undefined}
			{...inputRest}
		/>
	{:else if input === 'textarea'}
		<Textarea
			id={id}
			bind:value
			aria-describedby={describedBy}
			aria-invalid={error ? true : undefined}
			{...inputRest}
		/>
	{:else}
		<Input
			id={id}
			bind:value
			aria-describedby={describedBy}
			aria-invalid={error ? true : undefined}
			{...inputRest}
		/>
	{/if}
	{#if hint && !error}
		<p class="hint" id="{id}-hint">{hint}</p>
	{/if}
	{#if error}
		<!-- The message carries the semantic error colour; the icon and
		     the left border keep the signal from ever resting on
		     colour alone. -->
		<p class="error" id="{id}-error">
			<Icon name="alert" size={14} />
			<span>{error}</span>
		</p>
	{/if}
</div>

<style>
	/* the old app-shell prototype .field, tokens only. */
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.field > label {
		font-size: 13px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
	}

	.hint {
		margin: 0;
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.error {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0;
		padding-left: 10px;
		border-left: 3px solid var(--minerva-accent);
		font-size: 13px;
		color: var(--minerva-error-text);
	}
</style>
